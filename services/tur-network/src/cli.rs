// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The `tur-network` command line.
//!
//! Every command works on the files of the state directory and on nothing
//! else. There is no transport yet, so no command contacts another computer:
//!
//! * `identity init`, `identity show`: the key pair of this node.
//! * `invite create --role own-node|peer [--label <name>] [--minutes <n>]
//!   [--no-confirm]`: an invitation, and its ticket, which is printed once.
//! * `ticket inspect <ticket>`: who made a ticket and until when it is valid.
//! * `trust list`, `trust revoke <node>`: the trust list. A revocation is
//!   signed, and the daemon gives it to the person's other nodes.
//! * `trust set <node> [--abilities <a,b>] [--domain <text>]`: what a trusted
//!   node may do, and the failure domain the person knows it to be in.
//! * `site create|publish|list|show|name|export|import|unpin|cat`: sites.
//! * `site key export|import`: the secret key of a site, to publish from
//!   another computer.
//! * `store status`, `store gc`: the stored blobs.
//! * `settings show`, `settings set <name> <value>`: the settings.
//! * `codes`: the error-code registry.
//!
//! The state directory is `--state-dir`, or `$XDG_STATE_HOME/tur-network`, or
//! `$HOME/.local/state/tur-network`. A command that changes it holds its lock
//! ([`crate::files::StateLock`]) from before it reads anything until it is
//! done. While the daemon runs, such a command stops with
//! [`NetworkCode::StateInUse`]; the daemon has commands of its own for this.
//!
//! No command prints a secret key. The secret of an invitation is printed
//! only as part of its ticket, by the command that creates it.
//!
//! Exit status: 0 on success, 1 when a condition with an error code stopped
//! the command, 2 for a usage error.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Args, Parser, Subcommand, ValueEnum};
use ring::rand::{SecureRandom, SystemRandom};
use serde::Serialize;
use zeroize::Zeroize;

mod sites;

pub use sites::{SiteCommand, SiteKeyCommand, StoreCommand};

use crate::SCHEMA_VERSION;
use crate::codes::{CodeEntry, NetworkCode, NetworkError, registry};
use crate::files::{StateLock, read_optional};
use crate::identity::{self, KEY_FILE, NodeId, NodeSecret};
use crate::node::StateFile;
use crate::pairing::{Invitation, Inviter, PairSecret, Ticket};
use crate::record::Ability;
use crate::revocation::RevocationBook;
use crate::sealkeys::SealedSites;
use crate::settings::Settings;
use crate::trust::{Role, TrustEntry, TrustStore};

/// The parsed command line.
#[derive(Debug, Parser)]
#[command(
    name = "tur-network",
    version,
    about = "TUR Network: the identity, trusted nodes and sites of this computer. This version \
             works on local files only and contacts no other computer."
)]
pub struct Cli {
    /// The command to run.
    #[command(subcommand)]
    pub command: Command,
    /// Directory of the state files
    /// [default: $XDG_STATE_HOME/tur-network or ~/.local/state/tur-network]
    #[arg(long, value_name = "DIR", global = true)]
    pub state_dir: Option<PathBuf>,
    /// Print JSON instead of text
    #[arg(long, global = true)]
    pub json: bool,
}

/// The commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// The identity of this computer
    Identity {
        /// What to do.
        #[command(subcommand)]
        command: IdentityCommand,
    },
    /// Invitations for other nodes
    Invite {
        /// What to do.
        #[command(subcommand)]
        command: InviteCommand,
    },
    /// Tickets of other people
    Ticket {
        /// What to do.
        #[command(subcommand)]
        command: TicketCommand,
    },
    /// The nodes this computer trusts
    Trust {
        /// What to do.
        #[command(subcommand)]
        command: TrustCommand,
    },
    /// Sites: static content published under a key
    Site {
        /// What to do.
        #[command(subcommand)]
        command: SiteCommand,
    },
    /// The stored content
    Store {
        /// What to do.
        #[command(subcommand)]
        command: StoreCommand,
    },
    /// The settings
    Settings {
        /// What to do.
        #[command(subcommand)]
        command: SettingsCommand,
    },
    /// List the error codes and what they mean
    Codes,
}

/// The commands under `identity`.
#[derive(Debug, Subcommand)]
pub enum IdentityCommand {
    /// Create the key pair of this computer. An existing one is never replaced
    Init,
    /// Show the identifier of this computer
    Show,
}

/// The commands under `invite`.
#[derive(Debug, Subcommand)]
pub enum InviteCommand {
    /// Create an invitation and print its ticket, once. Give the ticket only
    /// to the person it is for
    Create(InviteArgs),
}

/// Arguments of `invite create`.
#[derive(Debug, Args)]
pub struct InviteArgs {
    /// Whose computer is invited
    #[arg(long, value_enum, value_name = "ROLE")]
    pub role: RoleArg,
    /// Name to use here for the invited node, instead of the one it gives
    #[arg(long, value_name = "NAME")]
    pub label: Option<String>,
    /// How long the invitation is valid, in minutes, at most one day
    #[arg(
        long,
        value_name = "N",
        default_value_t = 10,
        value_parser = clap::value_parser!(u64).range(1..=1440)
    )]
    pub minutes: u64,
    /// Trust whoever uses the ticket first, at once, without asking anybody
    /// here to compare the six digits. For set-ups that nobody attends
    #[arg(long)]
    pub no_confirm: bool,
}

/// A role on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RoleArg {
    /// Another computer of yours
    OwnNode,
    /// A computer of somebody else
    Peer,
}

impl RoleArg {
    fn role(self) -> Role {
        match self {
            RoleArg::OwnNode => Role::OwnNode,
            RoleArg::Peer => Role::Peer,
        }
    }
}

/// The commands under `ticket`.
#[derive(Debug, Subcommand)]
pub enum TicketCommand {
    /// Show who made a ticket and until when it is valid
    Inspect {
        /// The ticket, beginning with tur-pair:
        ticket: String,
    },
}

/// The commands under `trust`.
#[derive(Debug, Subcommand)]
pub enum TrustCommand {
    /// List the trusted and the revoked nodes
    List,
    /// Change what a trusted node may do, or where it is
    Set {
        /// The identifier of the node, as printed by the list
        node: String,
        /// Everything it may do from now on, separated by commas: connect,
        /// message, blob-fetch (fetch sites from here), blob-store (have
        /// sites kept here)
        #[arg(long, value_name = "LIST")]
        abilities: Option<String>,
        /// What it shares its fate with, such as home. Copies of a site on
        /// nodes with the same text count as one. An empty text removes it
        #[arg(long, value_name = "TEXT")]
        domain: Option<String>,
    },
    /// Stop trusting a node, here and on your other computers. They are told
    /// when they are connected next
    Revoke {
        /// The identifier of the node, as printed by the list
        node: String,
    },
}

/// The commands under `settings`.
#[derive(Debug, Subcommand)]
pub enum SettingsCommand {
    /// Show the settings
    Show,
    /// Change one setting
    Set {
        /// enabled, listen, lan_discovery, relays, max_peers, hosting_enabled,
        /// hosting_quota_bytes, hosting_quota_per_peer_bytes,
        /// peer_messages_per_minute, peer_streams_per_protocol,
        /// peer_blob_bytes_per_hour or peer_site_questions_per_minute
        name: String,
        /// true or false; addresses separated by commas; or a number
        value: String,
    },
}

/// Why a command failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// A condition with a registered error code.
    Coded(NetworkError),
    /// The command line asked for something that makes no sense.
    Usage(String),
    /// Something that cannot happen did. This is a bug.
    Internal(String),
    /// The result could not be written.
    Output(String),
}

impl Failure {
    /// The process exit status for this failure.
    pub fn exit_status(&self) -> u8 {
        match self {
            Failure::Usage(_) => 2,
            Failure::Coded(_) | Failure::Internal(_) | Failure::Output(_) => 1,
        }
    }
}

impl From<NetworkError> for Failure {
    fn from(error: NetworkError) -> Failure {
        Failure::Coded(error)
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Coded(error) => {
                let entry = error.code.entry();
                write!(
                    f,
                    "{}\n{}\n\nAction:\n{}\n\nTechnical detail:\n{}",
                    error.code, entry.user_message, entry.recovery_action, error.detail
                )
            }
            Failure::Usage(message) => write!(f, "error: {message}"),
            Failure::Internal(message) => write!(f, "internal error: {message}"),
            Failure::Output(message) => write!(f, "error: cannot write output: {message}"),
        }
    }
}

#[derive(Serialize)]
struct IdentityReport {
    schema_version: u32,
    kind: &'static str,
    node: NodeId,
    fingerprint: String,
}

#[derive(Serialize)]
struct InvitationReport {
    schema_version: u32,
    kind: &'static str,
    ticket: String,
    role: Role,
    confirm: bool,
    expires_at: u64,
}

#[derive(Serialize)]
struct TicketReport {
    schema_version: u32,
    kind: &'static str,
    inviter: NodeId,
    fingerprint: String,
    expires_at: u64,
    expired: bool,
}

#[derive(Serialize)]
struct TrustReport<'a> {
    schema_version: u32,
    kind: &'static str,
    entries: Vec<&'a TrustEntry>,
}

#[derive(Serialize)]
struct RevocationReport {
    schema_version: u32,
    kind: &'static str,
    node: NodeId,
    revoked_at: Option<u64>,
    /// The nodes that are to be told of it.
    to_be_told: Vec<NodeId>,
}

#[derive(Serialize)]
struct CodeReport {
    schema_version: u32,
    kind: &'static str,
    codes: Vec<CodeEntry>,
}

/// Runs the command line and returns the process exit status.
///
/// `args` includes the program name. Results go to `stdout`; usage errors
/// and failures go to `stderr`.
pub fn run<I, T>(args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(error) => {
            // Help and version requests arrive here too; they are not errors.
            let text = error.to_string();
            return if error.use_stderr() {
                let _ = stderr.write_all(text.as_bytes());
                2
            } else {
                let _ = stdout.write_all(text.as_bytes());
                0
            };
        }
    };
    match dispatch(&cli, stdout) {
        Ok(()) => 0,
        Err(failure) => {
            let _ = writeln!(stderr, "{failure}");
            failure.exit_status()
        }
    }
}

/// Whether a command changes the state directory.
fn writes_state(command: &Command) -> bool {
    match command {
        Command::Codes | Command::Ticket { .. } => false,
        Command::Identity { command } => matches!(command, IdentityCommand::Init),
        Command::Invite { .. } => true,
        Command::Trust { command } => !matches!(command, TrustCommand::List),
        Command::Site { command } => command.writes_state(),
        Command::Store { command } => matches!(command, StoreCommand::Gc),
        Command::Settings { command } => matches!(command, SettingsCommand::Set { .. }),
    }
}

fn dispatch(cli: &Cli, out: &mut dyn Write) -> Result<(), Failure> {
    let json = cli.json;
    // Held until the command is done.
    let _lock = if writes_state(&cli.command) {
        Some(StateLock::acquire(&state_directory(cli)?)?)
    } else {
        None
    };
    match &cli.command {
        Command::Codes => codes(json, out),
        Command::Ticket {
            command: TicketCommand::Inspect { ticket },
        } => ticket_inspect(ticket, json, out),
        Command::Identity { command } => {
            let directory = state_directory(cli)?;
            match command {
                IdentityCommand::Init => identity_init(&directory, json, out),
                IdentityCommand::Show => identity_show(&directory, json, out),
            }
        }
        Command::Invite {
            command: InviteCommand::Create(args),
        } => invite_create(&state_directory(cli)?, args, json, out),
        Command::Trust { command } => {
            let directory = state_directory(cli)?;
            let path = directory.join(StateFile::Trust.as_str());
            match command {
                TrustCommand::List => trust_list(&path, json, out),
                TrustCommand::Set {
                    node,
                    abilities,
                    domain,
                } => trust_set(
                    &path,
                    node,
                    abilities.as_deref(),
                    domain.as_deref(),
                    json,
                    out,
                ),
                TrustCommand::Revoke { node } => trust_revoke(&directory, node, json, out),
            }
        }
        Command::Site { command } => sites::site(&state_directory(cli)?, command, json, out),
        Command::Store { command } => sites::store(&state_directory(cli)?, command, json, out),
        Command::Settings { command } => {
            let path = state_directory(cli)?.join(StateFile::Settings.as_str());
            match command {
                SettingsCommand::Show => settings_show(&path, json, out),
                SettingsCommand::Set { name, value } => settings_set(&path, name, value, json, out),
            }
        }
    }
}

fn state_directory(cli: &Cli) -> Result<PathBuf, Failure> {
    if let Some(directory) = &cli.state_dir {
        return Ok(directory.clone());
    }
    let state_home = std::env::var_os("XDG_STATE_HOME");
    let home = std::env::var_os("HOME");
    default_state_directory(state_home.as_deref(), home.as_deref()).ok_or_else(|| {
        Failure::Usage(
            "neither XDG_STATE_HOME nor HOME is set to an absolute path; use --state-dir"
                .to_owned(),
        )
    })
}

/// The state directory for these values of `XDG_STATE_HOME` and `HOME`. As
/// the XDG Base Directory rules say, a relative path counts as not set.
fn default_state_directory(state_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    let absolute = |value: Option<&OsStr>| -> Option<PathBuf> {
        value.map(PathBuf::from).filter(|path| path.is_absolute())
    };
    absolute(state_home)
        .or_else(|| absolute(home).map(|home| home.join(".local").join("state")))
        .map(|base| base.join("tur-network"))
}

/// The time in Unix seconds.
fn now() -> Result<u64, Failure> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .map_err(|_| Failure::Usage("the clock of this computer is set before 1970".to_owned()))
}

fn random<const N: usize>() -> Result<[u8; N], Failure> {
    let mut bytes = [0u8; N];
    SystemRandom::new().fill(&mut bytes).map_err(|_| {
        NetworkError::new(
            NetworkCode::RandomUnavailable,
            "the operating system gave no random bytes",
        )
    })?;
    Ok(bytes)
}

fn emit(out: &mut dyn Write, text: &str) -> Result<(), Failure> {
    out.write_all(text.as_bytes())
        .map_err(|error| Failure::Output(error.to_string()))
}

fn emit_json<T: Serialize>(out: &mut dyn Write, report: &T) -> Result<(), Failure> {
    let mut json = serde_json::to_string_pretty(report)
        .map_err(|error| Failure::Internal(format!("cannot serialise the report: {error}")))?;
    json.push('\n');
    emit(out, &json)
}

fn identity_init(directory: &Path, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let mut seed: [u8; 32] = random()?;
    let secret = NodeSecret::from_seed(seed);
    seed.zeroize();
    identity::write_new(&directory.join(KEY_FILE), &secret)?;
    print_identity(&secret, json, out)
}

fn identity_show(directory: &Path, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let secret = identity::load(&directory.join(KEY_FILE))?;
    print_identity(&secret, json, out)
}

fn print_identity(secret: &NodeSecret, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let node = secret.node_id();
    if json {
        return emit_json(
            out,
            &IdentityReport {
                schema_version: SCHEMA_VERSION,
                kind: "identity",
                node,
                fingerprint: node.fingerprint(),
            },
        );
    }
    let fingerprint = node.fingerprint();
    emit(out, &format!("Node:  {node}\nShort: {fingerprint}\n"))
}

fn invite_create(
    directory: &Path,
    args: &InviteArgs,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let secret = identity::load(&directory.join(KEY_FILE))?;
    let settings = Settings::load(&directory.join(StateFile::Settings.as_str()))?;
    let trust = TrustStore::load(&directory.join(StateFile::Trust.as_str()))?;
    if trust.active_count() >= settings.max_peers as usize {
        return Err(Failure::Coded(NetworkError::new(
            NetworkCode::PeerLimit,
            format!("{} nodes are trusted", trust.active_count()),
        )));
    }
    let path = directory.join(StateFile::Invitations.as_str());
    let mut invitations = match read_optional(&path)? {
        Some(text) => Inviter::from_json(&text)?,
        None => Inviter::default(),
    };

    let now = now()?;
    let invitation = Invitation {
        inviter: secret.node_id(),
        secret: PairSecret::from_bytes(random()?),
        expires_at: now.saturating_add(args.minutes * 60),
        role: args.role.role(),
        abilities: vec![Ability::Connect, Ability::Message],
        label: args.label.clone(),
        confirm: !args.no_confirm,
        // Only a running node knows its addresses.
        hints: Vec::new(),
    };
    let ticket = invitation.ticket().to_text()?;
    let role = invitation.role;
    let confirm = invitation.confirm;
    let expires_at = invitation.expires_at;
    invitations.prune(now);
    invitations.add(invitation)?;
    crate::files::write_atomic(&path, &invitations.to_json()?)?;

    if json {
        return emit_json(
            out,
            &InvitationReport {
                schema_version: SCHEMA_VERSION,
                kind: "invitation",
                ticket,
                role,
                confirm,
                expires_at,
            },
        );
    }
    let next = if confirm {
        "Before the other node is trusted, compare the six digits that both computers\nshow, and \
         confirm them here."
    } else {
        "Whoever uses it first is trusted at once."
    };
    emit(
        out,
        &format!(
            "{ticket}\n\nThis ticket is valid for {} min and for one node. Give it only to the \
             person\nit is for. It is not shown again. {next}\n",
            args.minutes
        ),
    )
}

fn ticket_inspect(text: &str, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let ticket = Ticket::parse(text)?;
    let now = now()?;
    let expired = now >= ticket.expires_at;
    let fingerprint = ticket.inviter.fingerprint();
    if json {
        return emit_json(
            out,
            &TicketReport {
                schema_version: SCHEMA_VERSION,
                kind: "ticket",
                inviter: ticket.inviter,
                fingerprint,
                expires_at: ticket.expires_at,
                expired,
            },
        );
    }
    let validity = if expired {
        "expired".to_owned()
    } else {
        let minutes = (ticket.expires_at - now).div_ceil(60);
        format!("valid for {minutes} min")
    };
    emit(
        out,
        &format!(
            "Inviting node: {}\nShort:         {fingerprint}\nTicket:        {validity}\n",
            ticket.inviter
        ),
    )
}

fn trust_list(path: &Path, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    print_trust(&TrustStore::load(path)?, json, out)
}

/// Makes a new epoch due for the sealed sites that a node could read and is not
/// to read any more. It is written before the trust list, so that a command
/// that stops halfway makes one too many and never one too few.
fn note_lost_reader(
    directory: &Path,
    node: &NodeId,
    every: bool,
    revoked: bool,
) -> Result<(), Failure> {
    let path = directory.join(StateFile::SealedSites.as_str());
    let Some(text) = read_optional(&path)? else {
        return Ok(());
    };
    let mut sites = SealedSites::from_json(&text)?;
    if !sites.node_lost(node, every, revoked).is_empty() {
        crate::files::write_atomic(&path, &sites.to_json()?)?;
    }
    Ok(())
}

fn trust_set(
    path: &Path,
    node: &str,
    abilities: Option<&str>,
    domain: Option<&str>,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let node: NodeId = node.parse::<NodeId>()?;
    let mut store = TrustStore::load(path)?;
    let present = store.get(&node);
    let abilities = match abilities {
        Some(text) => parse_abilities(text)?,
        None => present
            .map(|entry| entry.abilities.clone())
            .unwrap_or_default(),
    };
    let domain = match domain {
        Some("") => None,
        Some(text) => Some(text.to_owned()),
        None => present.and_then(|entry| entry.domain.clone()),
    };
    let read_sealed = store.reads_sealed(&node);
    store.change(&node, abilities, domain)?;
    if read_sealed && !store.reads_sealed(&node) {
        let directory = path.parent().unwrap_or(Path::new("."));
        note_lost_reader(directory, &node, true, false)?;
    }
    store.save(path)?;
    print_trust(&store, json, out)
}

fn parse_abilities(text: &str) -> Result<Vec<Ability>, Failure> {
    let mut abilities: Vec<Ability> = Vec::new();
    for word in text.split(',').map(str::trim) {
        if word.is_empty() {
            continue;
        }
        match Ability::from_text(word) {
            Some(ability) => abilities.push(ability),
            None => {
                let known: Vec<&str> = Ability::all()
                    .iter()
                    .map(|ability| ability.as_str())
                    .collect();
                return Err(Failure::Usage(format!(
                    "{word:?} is no ability; the abilities are {}",
                    known.join(", ")
                )));
            }
        }
    }
    Ok(abilities)
}

fn print_trust(store: &TrustStore, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let entries: Vec<&TrustEntry> = store.iter().collect();
    if json {
        return emit_json(
            out,
            &TrustReport {
                schema_version: SCHEMA_VERSION,
                kind: "trust",
                entries,
            },
        );
    }
    if entries.is_empty() {
        return emit(out, "No node is trusted.\n");
    }
    let mut text = String::new();
    for entry in entries {
        let abilities: Vec<&str> = entry
            .abilities
            .iter()
            .map(|ability| ability.as_str())
            .collect();
        let standing = if entry.revoked_at.is_some() {
            "revoked".to_owned()
        } else {
            format!("may: {}", abilities.join(", "))
        };
        text.push_str(&format!(
            "{}\n  {} [{}] {standing}\n",
            entry.node, entry.label, entry.role
        ));
        if let Some(domain) = &entry.domain {
            text.push_str(&format!("  fails together with: {domain}\n"));
        }
    }
    emit(out, &text)
}

fn trust_revoke(
    directory: &Path,
    node: &str,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let node: NodeId = node.parse::<NodeId>()?;
    let path = directory.join(StateFile::Trust.as_str());
    let mut store = TrustStore::load(&path)?;
    let now = now()?;
    let read_sealed = store.reads_sealed(&node);
    // First of all it is out here. Telling the others comes after that.
    store.revoke(&node, now)?;
    note_lost_reader(directory, &node, read_sealed, true)?;
    store.save(&path)?;
    let to_be_told = queue_revocation(directory, node, &store, now)?;
    if json {
        let revoked_at = store.get(&node).and_then(|entry| entry.revoked_at);
        return emit_json(
            out,
            &RevocationReport {
                schema_version: SCHEMA_VERSION,
                kind: "revocation",
                node,
                revoked_at,
                to_be_told,
            },
        );
    }
    let mut text = format!("Node {node} is no longer trusted.\n");
    if !to_be_told.is_empty() {
        text.push_str(&format!(
            "Your other computers ({}) are told when they are connected next.\n",
            to_be_told.len()
        ));
    }
    emit(out, &text)
}

/// Signs the revocation of a node and queues it for the other nodes of this
/// person, which are returned. A computer without a key has paired with
/// nobody, so there is nobody to tell.
fn queue_revocation(
    directory: &Path,
    node: NodeId,
    store: &TrustStore,
    now: u64,
) -> Result<Vec<NodeId>, Failure> {
    let secret = match identity::load(&directory.join(KEY_FILE)) {
        Ok(secret) => secret,
        Err(error) if error.code == NetworkCode::KeyMissing => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let path = directory.join(StateFile::Revocations.as_str());
    let mut book = match read_optional(&path)? {
        Some(text) => RevocationBook::from_json(&text)?,
        None => RevocationBook::default(),
    };
    let to: BTreeSet<NodeId> = store.own_nodes().collect();
    book.forget_node(&node);
    book.issue(&secret, node, to.clone(), now)?;
    crate::files::write_atomic(&path, &book.to_json()?)?;
    Ok(to.into_iter().collect())
}

fn settings_show(path: &Path, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    print_settings(&Settings::load(path)?, json, out)
}

fn settings_set(
    path: &Path,
    name: &str,
    value: &str,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let mut settings = Settings::load(path)?;
    settings.set(name, value)?;
    settings.save(path)?;
    print_settings(&settings, json, out)
}

fn print_settings(settings: &Settings, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    if json {
        return emit_json(out, settings);
    }
    let relays = if settings.relays.is_empty() {
        "none".to_owned()
    } else {
        settings.relays.join(", ")
    };
    emit(
        out,
        &format!(
            "enabled:       {}\nlisten:        {}\nlan_discovery: {}\nrelays:        {relays}\n\
             max_peers:     {}\nhosting_enabled:              {}\n\
             hosting_quota_bytes:          {}\nhosting_quota_per_peer_bytes: {}\n\
             peer_messages_per_minute:       {}\npeer_streams_per_protocol:      {}\n\
             peer_blob_bytes_per_hour:       {}\npeer_site_questions_per_minute: {}\n\
             sealed_keys:    {}\nhosting_sealed: {}\n",
            settings.enabled,
            settings.listen,
            settings.lan_discovery,
            settings.max_peers,
            settings.hosting_enabled,
            settings.hosting_quota_bytes,
            settings.hosting_quota_per_peer_bytes,
            settings.peer_messages_per_minute,
            settings.peer_streams_per_protocol,
            settings.peer_blob_bytes_per_hour,
            settings.peer_site_questions_per_minute,
            settings.sealed_keys,
            settings.hosting_sealed
        ),
    )
}

fn codes(json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let entries = registry();
    if json {
        return emit_json(
            out,
            &CodeReport {
                schema_version: SCHEMA_VERSION,
                kind: "codes",
                codes: entries,
            },
        );
    }
    let mut text = String::new();
    for entry in entries {
        text.push_str(&format!(
            "{} [{}] {}\n  {}\n  What to do: {}\n\n",
            entry.code, entry.severity, entry.title, entry.user_message, entry.recovery_action
        ));
    }
    emit(out, &text)
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn the_command_line_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn the_state_directory_follows_the_xdg_rules() {
        let directory = |state_home: Option<&str>, home: Option<&str>| -> Option<PathBuf> {
            default_state_directory(state_home.map(OsStr::new), home.map(OsStr::new))
        };
        let from_home = Some(PathBuf::from("/home/a/.local/state/tur-network"));
        assert_eq!(
            directory(Some("/state"), Some("/home/a")),
            Some(PathBuf::from("/state/tur-network"))
        );
        assert_eq!(directory(None, Some("/home/a")), from_home);
        assert_eq!(directory(Some(""), Some("/home/a")), from_home);
        assert_eq!(directory(Some("relative"), Some("/home/a")), from_home);
        assert_eq!(directory(None, Some("relative")), None);
        assert_eq!(directory(None, None), None);
    }

    #[test]
    fn a_failure_says_what_to_do_and_has_a_status() {
        let failure = Failure::from(NetworkError::new(NetworkCode::KeyMissing, "no such file"));
        assert_eq!(failure.exit_status(), 1);
        let text = failure.to_string();
        assert!(text.starts_with("TUR-NETWORK-NODE-001\n"), "{text}");
        assert!(text.contains("identity init"), "{text}");
        assert!(text.ends_with("no such file"), "{text}");
        assert_eq!(Failure::Usage(String::new()).exit_status(), 2);
    }
}
