// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The command line: `run` is the daemon, and `names witness-init` prepares a
//! witness while no daemon runs. Everything else asks a running one.
//!
//! The exit code is 0 if it was done, 1 if it was not, and 2 for a command
//! line that cannot be understood.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::signal::unix::{SignalKind, signal};
use tur_network::hosting::MAX_COPIES;
use tur_network::record::Ability;
use tur_network::trust::Role;
use tur_network::{ContentId, NetworkCode};

use crate::cli_names;
pub use crate::cli_names::{
    ContactAddArgs, ContactCommand, ContactRemoveArgs, HistoryArgs, NameArgs, NamesCommand,
    NamesStateCommand, OffersArgs, StateExportArgs, SubmitArgs, WaitArgs, WitnessInitArgs,
};
use crate::cli_sealed;
pub use crate::cli_sealed::{
    OpenArgs, ReadKeyCommand, ResealArgs, SettingName, SettingsCommand, SettingsSetArgs, ShareArgs,
    TakeKeyArgs, UnshareArgs,
};
use crate::client::Client;
use crate::config::{Config, DEFAULT_MAX_STALE, NamesConfig, default_control, default_state_dir};
use crate::control::{
    self, Call, DEFAULT_MESSAGES, DEFAULT_MINUTES, MAX_MINUTES, MAX_RETURNED_MESSAGES, Nothing,
};
use crate::errors::{Failure, ShellCode};

const SUCCESS: u8 = 0;
const FAILURE: u8 = 1;
const USAGE: u8 = 2;

/// How often to ask whether an operation has ended.
pub(crate) const POLL: Duration = Duration::from_millis(300);

/// The command line.
#[derive(Debug, Parser)]
#[command(
    name = "tur-networkd",
    version,
    about = "TUR Network: connects this computer with the nodes it trusts. \"run\" is the daemon; \
             the other commands ask a daemon that is running, except \"names witness-init\"."
)]
pub struct Cli {
    /// What to do.
    #[command(subcommand)]
    pub command: Command,
    /// The control socket [default: $XDG_RUNTIME_DIR/tur-network/control.sock]
    #[arg(long, value_name = "PATH", global = true)]
    pub control: Option<PathBuf>,
}

/// The commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the daemon in the foreground
    Run(RunArgs),
    /// Show how the daemon and its connections are
    Status(OutputArgs),
    /// Switch participation on
    Enable(OutputArgs),
    /// Switch participation off and close every connection
    Disable(OutputArgs),
    /// Create an invitation for another node
    Invite(InviteArgs),
    /// Use a ticket from another node
    Join(JoinArgs),
    /// List the pairings that wait for somebody to compare the digits
    Pairings(OutputArgs),
    /// Trust the node that used a ticket of this one: the digits are the same
    Confirm(NodeArgs),
    /// Do not trust the node that used a ticket of this one
    Reject(NodeArgs),
    /// List the trusted and the revoked nodes
    Peers(OutputArgs),
    /// Change what is noted about a trusted node
    Peer {
        /// What to do
        #[command(subcommand)]
        command: PeerCommand,
    },
    /// Stop trusting a node
    Revoke(NodeArgs),
    /// Send a message to a trusted node
    Send(SendArgs),
    /// Show the messages that arrived
    Mailbox(MailboxArgs),
    /// What is kept on this computer for other nodes
    Hosting {
        /// What to do
        #[command(subcommand)]
        command: HostingCommand,
    },
    /// Publish, fetch and look after sites
    Site {
        /// What to do
        #[command(subcommand)]
        command: SiteCommand,
    },
    /// The settings about sealed sites
    Settings {
        /// What to do
        #[command(subcommand)]
        command: SettingsCommand,
    },
    /// Names on a ledger: who owns them and which sites they show
    Names {
        /// What to do
        #[command(subcommand)]
        command: NamesCommand,
    },
    /// What is stored on this computer
    Store {
        /// What to do
        #[command(subcommand)]
        command: StoreCommand,
    },
    /// Show the work that takes a while
    Operations(OutputArgs),
    /// Show what happens until interrupted, one JSON object for each line
    Watch,
    /// Stop the daemon
    Shutdown(OutputArgs),
}

/// The commands under `peer`.
#[derive(Debug, Subcommand)]
pub enum PeerCommand {
    /// Change what a node may do, and where it is said to be
    Set(PeerSetArgs),
}

/// The commands under `hosting`.
#[derive(Debug, Subcommand)]
pub enum HostingCommand {
    /// Show what is kept for others, and how much there may be
    Status(OutputArgs),
    /// Change whether and how much is kept for others
    Set(HostingSetArgs),
}

/// The commands under `site`.
#[derive(Debug, Subcommand)]
pub enum SiteCommand {
    /// Create the key of a new site and give it a name on this computer
    Create(SiteCreateArgs),
    /// Publish a directory as the next version of a site. Every file in it is
    /// published, hidden ones too; symbolic links are refused
    Publish(SitePublishArgs),
    /// List the sites this computer knows
    List(OutputArgs),
    /// Show a site, its copies and what is being done with it
    Status(SiteArgs),
    /// Ask for copies on nodes that keep sites for this one
    Replicate(SiteReplicateArgs),
    /// Fetch a site from trusted nodes, and follow its later versions
    Fetch(SiteFetchArgs),
    /// Give up the copy of a site that was fetched or imported. The read keys of
    /// a sealed site go with it
    Unpin(SiteUnpinArgs),
    /// Withdraw every version of a site of this computer so far
    Withdraw(SiteArgs),
    /// Write a site to a new directory, to carry it on any medium. Its key is
    /// not in it
    Export(SiteExportArgs),
    /// Verify a site that was exported, and take it over
    Import(SiteImportArgs),
    /// Let a node read a sealed site of this computer
    Share(ShareArgs),
    /// Give a node no more keys of a sealed site of this computer. What it has,
    /// it keeps
    Unshare(UnshareArgs),
    /// Publish a sealed site as it is now under a new key
    Rotate(SiteArgs),
    /// Seal every file of a site again with other keys, and publish it.
    /// Everything is stored again and sent again to every node
    Reseal(ResealArgs),
    /// Write the files of a sealed site to a new directory, readable. For one
    /// file there is "tur-network site cat", which also works while the daemon
    /// runs
    Open(OpenArgs),
    /// The key that opens a sealed site
    ReadKey {
        /// What to do
        #[command(subcommand)]
        command: ReadKeyCommand,
    },
}

/// The commands under `store`.
#[derive(Debug, Subcommand)]
pub enum StoreCommand {
    /// Show how much is stored, and why
    Status(OutputArgs),
}

/// Options of `run`.
#[derive(Debug, Args)]
pub struct RunArgs {
    /// The state directory [default: $XDG_STATE_HOME/tur-network]
    #[arg(long, value_name = "DIR")]
    pub state_dir: Option<PathBuf>,
    /// The only address to listen on, such as 192.0.2.7:4433 [default: every
    /// address, on a port the system chooses]
    #[arg(long, value_name = "ADDRESS")]
    pub bind: Option<SocketAddr>,
    /// Let browsers on this computer read sites at
    /// http://<site identifier>.localhost:<port>/. The address has to be a
    /// loopback address, such as 127.0.0.1:8088 [default: no gateway]
    #[arg(long, value_name = "ADDRESS")]
    pub gateway: Option<SocketAddr>,
    /// Follow the ledger of names with this genesis document [default: no
    /// names]
    #[arg(long, value_name = "GENESIS_FILE")]
    pub names_ledger: Option<PathBuf>,
    /// Be a witness of the ledger, and let every node connect for that. This
    /// node has to be in the genesis document. Without a record of its votes it
    /// is silent at first; see "names witness-init"
    #[arg(long, requires = "names_ledger")]
    pub names_witness: bool,
    /// The address of a witness, NODE@ADDRESS, to add to those that are saved.
    /// Can be given several times
    #[arg(long, value_name = "CONTACT", requires = "names_ledger")]
    pub names_contact: Vec<String>,
    /// For how many seconds after the witnesses last confirmed it browsers are
    /// shown what a name shows [default: 600]
    #[arg(long, value_name = "SECONDS", requires = "names_ledger")]
    pub names_max_stale: Option<u64>,
    /// A PEM file with certificates to accept for relays, in addition to those
    /// of the public authorities. For a relay with a certificate of its own
    #[arg(long, value_name = "FILE")]
    pub relay_ca: Option<PathBuf>,
    /// What this node calls itself when it pairs
    #[arg(long, value_name = "NAME", default_value = "")]
    pub label: String,
    /// Tell peers loopback addresses too, and dial them. For tests
    #[arg(long)]
    pub allow_loopback: bool,
    /// Run even as root. For tests in network namespaces
    #[arg(long)]
    pub allow_root: bool,
    /// Write whole node identifiers to the log
    #[arg(long)]
    pub verbose_ids: bool,
}

/// How to print.
#[derive(Debug, Clone, Copy, Args)]
pub struct OutputArgs {
    /// Print the result as JSON
    #[arg(long)]
    pub json: bool,
}

/// Options of `invite`.
#[derive(Debug, Args)]
pub struct InviteArgs {
    /// Whose node is invited
    #[arg(long, value_enum, value_name = "ROLE")]
    pub role: RoleArg,
    /// What to call it here [default: what it calls itself]
    #[arg(long, value_name = "NAME")]
    pub label: Option<String>,
    /// For how many minutes the ticket is valid
    #[arg(
        long,
        value_name = "N",
        default_value_t = DEFAULT_MINUTES,
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_MINUTES))
    )]
    pub minutes: u32,
    /// Trust whoever uses the ticket first, without a person who compares the
    /// digits. For computers nobody sits at
    #[arg(long)]
    pub no_confirm: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `join`.
#[derive(Debug, Args)]
pub struct JoinArgs {
    /// The ticket, or - to read it from the standard input, where other users
    /// of this computer cannot see it
    pub ticket: String,
    /// Whose node created the ticket
    #[arg(long, value_enum, value_name = "ROLE")]
    pub role: RoleArg,
    /// Do not wait for the other person and do not show the digits; "pairings"
    /// has them. With --json it is always like this
    #[arg(long)]
    pub no_wait: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of the commands that are about one node.
#[derive(Debug, Args)]
pub struct NodeArgs {
    /// The identifier of the node
    pub node: String,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `send`.
#[derive(Debug, Args)]
pub struct SendArgs {
    /// The identifier of the node
    pub to: String,
    /// The text, or - to read it from the standard input, where other users of
    /// this computer cannot see it
    pub body: String,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `mailbox`.
#[derive(Debug, Args)]
pub struct MailboxArgs {
    /// Remove the messages that are shown
    #[arg(long)]
    pub clear: bool,
    /// How many messages to show, the oldest first
    #[arg(
        long,
        value_name = "N",
        default_value_t = DEFAULT_MESSAGES,
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_RETURNED_MESSAGES))
    )]
    pub limit: u32,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `peer set`. What is left out stays as it is.
#[derive(Debug, Args)]
pub struct PeerSetArgs {
    /// The identifier of the node
    pub node: String,
    /// Everything it may do, separated by commas: connect, message, blob-fetch
    /// (fetch sites from here), blob-store (have sites kept here), seal-keys (of
    /// a node of your own: read every sealed site that is published here)
    #[arg(long, value_name = "LIST", value_delimiter = ',', value_parser = ability)]
    pub abilities: Option<Vec<Ability>>,
    /// Its failure domain: a word for what it shares its fate with, such as the
    /// house it is in. Copies in one domain count once. "" removes it
    #[arg(long, value_name = "LABEL")]
    pub domain: Option<String>,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `hosting set`. What is left out stays as it is.
#[derive(Debug, Args)]
pub struct HostingSetArgs {
    /// Keep sites for nodes with the ability blob-store
    #[arg(long, conflicts_with = "off")]
    pub on: bool,
    /// Keep nothing for others, and delete what is kept
    #[arg(long)]
    pub off: bool,
    /// How many bytes to keep for all of them together
    #[arg(long, value_name = "BYTES")]
    pub quota: Option<u64>,
    /// How many bytes to keep for each of them
    #[arg(long, value_name = "BYTES")]
    pub per_peer: Option<u64>,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `site create`.
#[derive(Debug, Args)]
pub struct SiteCreateArgs {
    /// What to call it on this computer: a-z, 0-9 and -
    pub name: String,
    /// The title others will see
    #[arg(long, value_name = "TITLE")]
    pub title: Option<String>,
    /// Encrypt the site: only nodes you choose can read it, also where copies
    /// are kept. It cannot be changed later
    #[arg(long)]
    pub sealed: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of the commands that are about one site.
#[derive(Debug, Args)]
pub struct SiteArgs {
    /// Its identifier, or its name on this computer
    pub site: String,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `site unpin`.
#[derive(Debug, Args)]
pub struct SiteUnpinArgs {
    /// The identifier of the site, or its name on this computer
    pub site: String,
    /// Yes, also the read keys of a sealed site that can be read here
    #[arg(long)]
    pub yes: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `site publish`.
#[derive(Debug, Args)]
pub struct SitePublishArgs {
    /// The directory
    pub directory: PathBuf,
    /// The identifier of the site, or its name on this computer
    #[arg(long, value_name = "SITE")]
    pub site: String,
    /// A new title [default: the site keeps the one it has]
    #[arg(long, value_name = "TITLE")]
    pub title: Option<String>,
    /// Return when it is done, and not when it has begun
    #[arg(long)]
    pub wait: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `site replicate`.
#[derive(Debug, Args)]
pub struct SiteReplicateArgs {
    /// The identifier of the site, or its name on this computer
    pub site: String,
    /// How many copies there should be on other nodes
    #[arg(
        long,
        value_name = "N",
        value_parser = clap::value_parser!(u8).range(0..=i64::from(MAX_COPIES))
    )]
    pub copies: u8,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `site fetch`.
#[derive(Debug, Args)]
pub struct SiteFetchArgs {
    /// The identifier of the site, or its name on this computer
    pub site: String,
    /// The only node to ask [default: every trusted node]
    #[arg(long, value_name = "NODE")]
    pub from: Option<String>,
    /// Return when it is done, and not when it has begun
    #[arg(long)]
    pub wait: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `site export`.
#[derive(Debug, Args)]
pub struct SiteExportArgs {
    /// The identifier of the site, or its name on this computer
    pub site: String,
    /// A directory that is empty or does not exist
    pub directory: PathBuf,
    /// Return when it is done, and not when it has begun
    #[arg(long)]
    pub wait: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `site import`.
#[derive(Debug, Args)]
pub struct SiteImportArgs {
    /// The directory that "site export" has written
    pub directory: PathBuf,
    /// Of a sealed site, take the version in the package even if it cannot be
    /// read here and the one that is here can. That one is then given up
    #[arg(long)]
    pub replace_readable: bool,
    /// Return when it is done, and not when it has begun
    #[arg(long)]
    pub wait: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

fn ability(text: &str) -> Result<Ability, String> {
    Ability::from_text(text).ok_or_else(|| format!("{text} is not a known ability"))
}

/// Whose node it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RoleArg {
    /// A node of the same person
    OwnNode,
    /// A node of somebody else
    Peer,
}

impl From<RoleArg> for Role {
    fn from(role: RoleArg) -> Role {
        match role {
            RoleArg::OwnNode => Role::OwnNode,
            RoleArg::Peer => Role::Peer,
        }
    }
}

/// Runs the program with these arguments and returns its exit code.
pub fn run<I, T>(arguments: I) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(arguments) {
        Ok(cli) => cli,
        Err(error) => {
            // Also --help and --version, which are no failures.
            let _ = error.print();
            return if error.use_stderr() { USAGE } else { SUCCESS };
        }
    };
    match execute(cli) {
        Ok(()) => SUCCESS,
        Err(failure) => {
            let _ = writeln!(std::io::stderr().lock(), "{failure}");
            FAILURE
        }
    }
}

fn execute(cli: Cli) -> Result<(), Failure> {
    // Needs no socket, so it does not matter whether there is a place for one.
    if let Command::Names {
        command: NamesCommand::WitnessInit(arguments),
    } = cli.command
    {
        return cli_names::witness_init(arguments, &mut std::io::stdout().lock());
    }
    let control = cli
        .control
        .or_else(|| default_control(std::env::var_os("XDG_RUNTIME_DIR").as_deref()))
        .ok_or_else(|| {
            Failure::new(
                ShellCode::SocketUnusable,
                "XDG_RUNTIME_DIR is not set; use --control",
            )
        })?;
    if let Command::Run(arguments) = cli.command {
        return run_daemon(arguments, control);
    }
    let mut client = Client::connect(&control)?;
    let mut stdout = std::io::stdout().lock();
    ask(cli.command, &control, &mut client, &mut stdout)
}

/// The state directory that was given, or the usual one.
pub(crate) fn state_directory(given: Option<PathBuf>) -> Result<PathBuf, Failure> {
    let state_home = std::env::var_os("XDG_STATE_HOME");
    let home = std::env::var_os("HOME");
    given
        .or_else(|| default_state_dir(state_home.as_deref(), home.as_deref()))
        .ok_or_else(|| {
            Failure::new(
                ShellCode::Internal,
                "there is no state directory; use --state-dir",
            )
        })
}

fn run_daemon(arguments: RunArgs, control: PathBuf) -> Result<(), Failure> {
    let state_dir = state_directory(arguments.state_dir)?;
    let mut config = Config::new(state_dir, control);
    config.bind = arguments.bind;
    config.gateway = arguments.gateway;
    config.relay_ca = arguments.relay_ca;
    config.label = arguments.label;
    config.allow_loopback = arguments.allow_loopback;
    config.allow_root = arguments.allow_root;
    config.verbose_ids = arguments.verbose_ids;
    config.names = arguments.names_ledger.map(|ledger| NamesConfig {
        ledger,
        witness: arguments.names_witness,
        contacts: arguments.names_contact,
        max_stale: arguments.names_max_stale.unwrap_or(DEFAULT_MAX_STALE),
    });
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| Failure::new(ShellCode::Internal, error))?;
    let result = runtime.block_on(async {
        let mut terminate = signal(SignalKind::terminate()).map_err(no_signals)?;
        let mut interrupt = signal(SignalKind::interrupt()).map_err(no_signals)?;
        let shutdown = async move {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = interrupt.recv() => {}
            }
        };
        crate::daemon::run(config, shutdown).await
    });
    // The transport may still have threads that wait for the system.
    runtime.shutdown_timeout(Duration::from_secs(1));
    result
}

fn no_signals(error: std::io::Error) -> Failure {
    Failure::new(ShellCode::Internal, error)
}

/// Asks the daemon and prints the answer.
fn ask(
    command: Command,
    control: &Path,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    match command {
        // Handled before there is a client.
        Command::Run(_) => Ok(()),
        Command::Status(output) => {
            let value = client.call(&Call::Status(Nothing {}))?;
            show(out, output, value, status_text)
        }
        Command::Enable(output) => {
            let value = client.call(&Call::Enable(Nothing {}))?;
            show(out, output, value, participation_text)
        }
        Command::Disable(output) => {
            let value = client.call(&Call::Disable(Nothing {}))?;
            show(out, output, value, participation_text)
        }
        Command::Invite(arguments) => {
            let value = client.call(&Call::Invite(control::Invite {
                role: arguments.role.into(),
                label: arguments.label,
                minutes: Some(arguments.minutes),
                confirm: !arguments.no_confirm,
            }))?;
            let confirm = !arguments.no_confirm;
            show(
                out,
                arguments.output,
                value,
                |invitation: control::Invitation| invitation_text(invitation, confirm),
            )
        }
        Command::Join(arguments) => join(arguments, control, client, out),
        Command::Pairings(output) => {
            let value = client.call(&Call::Pairings(Nothing {}))?;
            show(out, output, value, pairings_text)
        }
        Command::Confirm(arguments) => {
            let value = client.call(&Call::Confirm(control::Confirm {
                node: arguments.node,
            }))?;
            show(out, arguments.output, value, |_: Nothing| {
                "Confirmed.\n".to_owned()
            })
        }
        Command::Reject(arguments) => {
            let value = client.call(&Call::Reject(control::Confirm {
                node: arguments.node,
            }))?;
            show(out, arguments.output, value, |_: Nothing| {
                "Rejected. The ticket cannot be used again.\n".to_owned()
            })
        }
        Command::Peers(output) => {
            let value = client.call(&Call::Peers(Nothing {}))?;
            show(out, output, value, peers_text)
        }
        Command::Peer {
            command: PeerCommand::Set(arguments),
        } => {
            let value = client.call(&Call::PeerSet(control::PeerSet {
                node: arguments.node,
                abilities: arguments.abilities,
                domain: arguments.domain,
            }))?;
            show(out, arguments.output, value, |peer: control::Peer| {
                peers_text(control::Peers { peers: vec![peer] })
            })
        }
        Command::Hosting { command } => hosting(command, client, out),
        Command::Site { command } => site(command, client, out),
        Command::Settings { command } => cli_sealed::settings(command, client, out),
        Command::Names { command } => cli_names::ask(command, client, out),
        Command::Store {
            command: StoreCommand::Status(output),
        } => {
            let value = client.call(&Call::Store(Nothing {}))?;
            show(out, output, value, store_text)
        }
        Command::Operations(output) => {
            let value = client.call(&Call::Operations(Nothing {}))?;
            show(out, output, value, |all: control::Operations| {
                if all.operations.is_empty() {
                    return "Nothing is being done.\n".to_owned();
                }
                all.operations.iter().map(operation_text).collect()
            })
        }
        Command::Revoke(arguments) => {
            let value = client.call(&Call::Revoke(control::Revoke {
                node: arguments.node,
            }))?;
            show(out, arguments.output, value, |_: Nothing| {
                "Revoked.\n".to_owned()
            })
        }
        Command::Send(arguments) => {
            let value = client.call(&Call::Send(control::Send {
                to: arguments.to,
                body: argument_or_input(arguments.body)?,
            }))?;
            show(out, arguments.output, value, |sent: control::Sent| {
                format!("Message {} waits to be delivered.\n", sent.message_id)
            })
        }
        Command::Mailbox(arguments) => {
            let value = client.call(&Call::Mailbox(control::ReadMailbox {
                clear: arguments.clear,
                limit: Some(arguments.limit),
            }))?;
            show(out, arguments.output, value, messages_text)
        }
        Command::Watch => {
            client.call(&Call::Subscribe(Nothing {}))?;
            while let Some(event) = client.next_event()? {
                let line = control::event_line(&event.event, event.data);
                print(out, &line)?;
            }
            Ok(())
        }
        Command::Shutdown(output) => {
            let value = client.call(&Call::Shutdown(Nothing {}))?;
            show(out, output, value, |_: Nothing| "Stopping.\n".to_owned())
        }
    }
}

/// Uses a ticket. For a person it also shows the digits and waits until the
/// other person has compared them.
fn join(
    arguments: JoinArgs,
    control: &Path,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    // What "invite" has printed below the ticket may be there too.
    let text = argument_or_input(arguments.ticket)?;
    let ticket = text.trim().lines().next().unwrap_or_default();
    let call = Call::Join(control::Join {
        ticket: ticket.to_owned(),
        role: arguments.role.into(),
    });
    if arguments.output.json || arguments.no_wait {
        let value = client.call(&call)?;
        return show(out, arguments.output, value, |joining: control::Joining| {
            format!(
                "Pairing with node {}. \"pairings\" shows the digits to compare, and \"peers\" \
                 shows the node when it is done.\n",
                joining.node
            )
        });
    }
    // Before the ticket is used, so that nothing is missed.
    let mut events = Client::connect(control)?;
    events.call(&Call::Subscribe(Nothing {}))?;
    let joining = read::<control::Joining>(client.call(&call)?)?;
    print(
        out,
        &format!("Asking node {} to pair.\n", joining.node.fingerprint()),
    )?;
    while let Some(event) = events.next_event()? {
        if event.data["node"] != joining.node.to_string() {
            continue;
        }
        let text = |name: &str| plain(event.data[name].as_str().unwrap_or_default());
        match event.event.as_str() {
            "pairing_waiting" => {
                let code = text("short_code");
                let text = format!(
                    "Digits: {code}\nCompare them with the other person, who confirms if they are \
                     the same. Waiting for that.\n"
                );
                print(out, &text)?;
            }
            "paired" => {
                let text = format!("Paired with {}.\n", text("label"));
                return print(out, &text);
            }
            "pairing_failed" => {
                let failure = NetworkCode::from_text(&text("code")).map(Failure::from);
                return Err(failure.unwrap_or_else(|| {
                    Failure::new(ShellCode::Internal, "the daemon gave no known reason")
                }));
            }
            _ => {}
        }
    }
    Err(Failure::new(
        ShellCode::Unavailable,
        "it stopped before the pairing was done",
    ))
}

fn hosting(
    command: HostingCommand,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let (call, output) = match command {
        HostingCommand::Status(output) => (Call::Hosting(Nothing {}), output),
        HostingCommand::Set(arguments) => (
            Call::HostingSet(control::HostingSet {
                enabled: (arguments.on || arguments.off).then_some(arguments.on),
                quota_bytes: arguments.quota,
                per_peer_bytes: arguments.per_peer,
            }),
            arguments.output,
        ),
    };
    let value = client.call(&call)?;
    show(out, output, value, hosting_text)
}

fn site(command: SiteCommand, client: &mut Client, out: &mut impl Write) -> Result<(), Failure> {
    match command {
        SiteCommand::Create(arguments) => {
            let value = client.call(&Call::SiteCreate(control::SiteCreate {
                name: arguments.name,
                title: arguments.title,
                sealed: arguments.sealed,
            }))?;
            show(
                out,
                arguments.output,
                value,
                |made: control::SiteCreated| {
                    if arguments.sealed {
                        cli_sealed::created_text(&made)
                    } else {
                        format!("{}\n", made.site)
                    }
                },
            )
        }
        SiteCommand::Publish(arguments) => {
            let call = Call::SitePublish(control::SitePublish {
                site: arguments.site,
                directory: absolute(&arguments.directory)?,
                title: arguments.title,
            });
            operation(&call, arguments.wait, arguments.output, client, out)
        }
        SiteCommand::List(output) => {
            let value = client.call(&Call::SiteList(Nothing {}))?;
            show(out, output, value, sites_text)
        }
        SiteCommand::Status(arguments) => {
            let value = client.call(&Call::SiteStatus(control::SiteName {
                site: arguments.site,
            }))?;
            show(out, arguments.output, value, site_text)
        }
        SiteCommand::Replicate(arguments) => {
            let value = client.call(&Call::SiteReplicate(control::SiteReplicate {
                site: arguments.site,
                copies: arguments.copies,
            }))?;
            show(out, arguments.output, value, replication_text)
        }
        SiteCommand::Fetch(arguments) => {
            let call = Call::SiteFetch(control::SiteFetch {
                site: arguments.site,
                from: arguments.from,
            });
            operation(&call, arguments.wait, arguments.output, client, out)
        }
        SiteCommand::Unpin(arguments) => {
            let value = client.call(&Call::SiteUnpin(control::SiteUnpin {
                site: arguments.site,
                confirm: arguments.yes,
            }))?;
            show(out, arguments.output, value, |_: Nothing| {
                "Your copy was given up. What nothing else needs is deleted.\n".to_owned()
            })
        }
        SiteCommand::Withdraw(arguments) => {
            let value = client.call(&Call::SiteWithdraw(control::SiteName {
                site: arguments.site,
            }))?;
            show(out, arguments.output, value, |_: Nothing| {
                "Withdrawn. Nodes that hear of it stop giving it out. Copies that people have \
                 fetched stay with them.\n"
                    .to_owned()
            })
        }
        SiteCommand::Export(arguments) => {
            let call = Call::SiteExport(control::SiteExport {
                site: arguments.site,
                directory: absolute(&arguments.directory)?,
            });
            operation(&call, arguments.wait, arguments.output, client, out)
        }
        SiteCommand::Import(arguments) => {
            let call = Call::SiteImport(control::SiteImport {
                directory: absolute(&arguments.directory)?,
                replace_readable: arguments.replace_readable,
            });
            operation(&call, arguments.wait, arguments.output, client, out)
        }
        SiteCommand::Share(arguments) => cli_sealed::share(arguments, client, out),
        SiteCommand::Unshare(arguments) => cli_sealed::unshare(arguments, client, out),
        SiteCommand::Rotate(arguments) => cli_sealed::rotate(arguments, client, out),
        SiteCommand::Reseal(arguments) => cli_sealed::reseal(arguments, client, out),
        SiteCommand::Open(arguments) => cli_sealed::open(arguments, client, out),
        SiteCommand::ReadKey { command } => cli_sealed::read_key(command, client, out),
    }
}

/// The path as the daemon needs it, which has another working directory.
pub(crate) fn absolute(path: &Path) -> Result<String, Failure> {
    let unusable = |detail: String| Failure::new(ShellCode::RequestInvalid, detail);
    std::path::absolute(path)
        .map_err(|error| unusable(format!("{}: {error}", path.display())))?
        .into_os_string()
        .into_string()
        .map_err(|_| unusable("the path is not UTF-8".to_owned()))
}

/// Begins an operation and, if asked to, waits until it has ended.
pub(crate) fn operation(
    call: &Call,
    wait: bool,
    output: OutputArgs,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let mut value = client.call(call)?;
    let mut operation = read::<control::Operation>(value.clone())?;
    while wait && operation.state == control::Progress::Running {
        std::thread::sleep(POLL);
        let all = client.call(&Call::Operations(Nothing {}))?;
        let all = read::<control::Operations>(all)?;
        operation = all
            .operations
            .into_iter()
            .find(|other| other.id == operation.id)
            .ok_or_else(|| Failure::new(ShellCode::Internal, "the operation is forgotten"))?;
        value = control::to_value(&operation)?;
    }
    show(out, output, value, |operation: control::Operation| {
        operation_text(&operation)
    })?;
    match (operation.code, operation.message) {
        (Some(code), Some(message)) => Err(Failure { code, message }),
        _ => Ok(()),
    }
}

/// The argument itself, or the whole standard input if it is `-`.
fn argument_or_input(argument: String) -> Result<String, Failure> {
    if argument != "-" {
        return Ok(argument);
    }
    let mut text = String::new();
    // More than the daemon would take, so that it can say so.
    std::io::stdin()
        .lock()
        .take(control::MAX_LINE as u64)
        .read_to_string(&mut text)
        .map_err(|error| Failure::new(ShellCode::Internal, error))?;
    Ok(text)
}

pub(crate) fn show<T: DeserializeOwned>(
    out: &mut impl Write,
    output: OutputArgs,
    value: Value,
    text: impl FnOnce(T) -> String,
) -> Result<(), Failure> {
    if output.json {
        return print(out, &format!("{value:#}\n"));
    }
    let result = read::<T>(value)?;
    print(out, &text(result))
}

pub(crate) fn read<T: DeserializeOwned>(value: Value) -> Result<T, Failure> {
    serde_json::from_value(value).map_err(|error| Failure::new(ShellCode::Internal, error))
}

pub(crate) fn print(out: &mut impl Write, text: &str) -> Result<(), Failure> {
    out.write_all(text.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|error| Failure::new(ShellCode::Internal, error))
}

/// A text another person chose, without anything a terminal would act on.
pub(crate) fn plain(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_control() && character != '\n' {
                '\u{fffd}'
            } else {
                character
            }
        })
        .collect()
}

fn listening_text(enabled: bool, listen: bool, listening: &[String]) -> String {
    if !enabled {
        "Participation is off.\n".to_owned()
    } else if !listen {
        "Participation is on, but the setting listen is off: no other node is reached.\n".to_owned()
    } else if listening.is_empty() {
        "Participation is on, but no network socket is open.\n".to_owned()
    } else {
        format!(
            "Participation is on. Listening on {}.\n",
            listening.join(", ")
        )
    }
}

fn participation_text(participation: control::Participation) -> String {
    listening_text(
        participation.enabled,
        participation.listen,
        &participation.listening,
    )
}

fn status_text(status: control::Status) -> String {
    let mut text = format!("Node {} ({})\n", status.node, status.fingerprint);
    text += &listening_text(status.enabled, status.listen, &status.listening);
    if let Some(code) = &status.bind_failure {
        text += &format!("The network socket could not be opened: {code}\n");
    }
    if !status.addresses.is_empty() {
        text += &format!("Peers are told: {}\n", status.addresses.join(", "));
    }
    if !status.relays.is_empty() {
        text += &format!("Relays in the settings: {}\n", status.relays.join(", "));
    }
    for peer in &status.peers {
        let link = match (peer.link, peer.path) {
            (control::Link::Connected, Some(control::Path::Direct)) => "connected directly",
            (control::Link::Connected, Some(control::Path::Relayed)) => "connected through a relay",
            (control::Link::Connected, _) => "connected",
            (control::Link::Connecting, _) => "connecting",
            (control::Link::Disconnected, _) => "not connected",
        };
        text += &format!(
            "  {} {} {}: {link}, {} waiting\n",
            peer.fingerprint,
            plain(&peer.label),
            if peer.trusted {
                "(trusted)"
            } else {
                "(not trusted)"
            },
            peer.outbox
        );
    }
    if let Some(gateway) = &status.gateway {
        let port = gateway.rsplit(':').next().unwrap_or_default();
        text += &format!("Browsers: http://<site identifier>.localhost:{port}/\n");
    }
    if status.pairings > 0 {
        text += &format!(
            "{} pairings wait for somebody to compare the digits: see \"pairings\".\n",
            status.pairings
        );
    }
    if status.operations > 0 {
        text += &format!("{} operations are running.\n", status.operations);
    }
    if status.slow_streams > 0 {
        text += &format!(
            "{} streams were given up because the other node read too slowly.\n",
            status.slow_streams
        );
    }
    text += &format!("Mailbox: {} messages\n", status.mailbox);
    if status.mailbox_dropped > 0 {
        text += &format!(
            "The mailbox was full; {} messages were dropped.\n",
            status.mailbox_dropped
        );
    }
    if !status.unsaved.is_empty() {
        text += &format!("NOT SAVED: {}\n", status.unsaved.join(", "));
    }
    text
}

fn invitation_text(invitation: control::Invitation, confirm: bool) -> String {
    let mut text = format!("{}\n", invitation.ticket);
    if invitation.addresses == 0 {
        text +=
            "This node has no address to put into the ticket, so the other one cannot find it.\n";
    }
    if confirm {
        text += "When it was used, \"pairings\" shows six digits. If they are the same as on the \
                 other computer, use \"confirm\"; if not, \"reject\".\n";
    }
    text
}

fn pairings_text(pairings: control::Pairings) -> String {
    if pairings.pairings.is_empty() {
        return "No pairing waits.\n".to_owned();
    }
    let mut text = String::new();
    for pairing in &pairings.pairings {
        let next = if pairing.confirmed {
            "confirmed; the other node is away"
        } else if pairing.confirm_here {
            "waits for you"
        } else {
            "waits for the other person"
        };
        text += &format!(
            "{} {} {}\n  digits {}, since {} s: {next}\n",
            pairing.node,
            pairing.role,
            plain(&pairing.label),
            pairing.short_code,
            pairing.age
        );
    }
    text
}

fn peers_text(peers: control::Peers) -> String {
    if peers.peers.is_empty() {
        return "No other node is known.\n".to_owned();
    }
    let mut text = String::new();
    for peer in &peers.peers {
        text += &format!("{} {} {}", peer.node, peer.role, plain(&peer.label));
        if let Some(code) = &peer.short_code {
            text += &format!(" code {code}");
        }
        if peer.revoked_at.is_some() {
            text += " REVOKED";
        }
        if let Some(node) = &peer.revoked_by {
            text += &format!(" by your node {}", node.fingerprint());
        }
        text.push('\n');
        if peer.revoked_at.is_some() {
            continue;
        }
        let abilities: Vec<&str> = peer.abilities.iter().map(|one| one.as_str()).collect();
        text += &format!("  may: {}", abilities.join(", "));
        if let Some(domain) = &peer.domain {
            text += &format!("; failure domain: {}", plain(domain));
        }
        if peer.wrong_blobs > 0 {
            text += &format!("; sent {} WRONG BLOBS", peer.wrong_blobs);
        }
        text.push('\n');
    }
    text
}

fn pins_text(pins: &[control::Pinned]) -> String {
    let mut text = String::new();
    for pin in pins {
        let why = match (pin.reason, &pin.for_node) {
            (control::Reason::Published, _) => "published here".to_owned(),
            (control::Reason::Fetched, _) => "fetched or imported".to_owned(),
            (control::Reason::Hosted, Some(node)) => {
                format!("kept for node {}", node.fingerprint())
            }
            (control::Reason::Hosted, None) => "kept for another node".to_owned(),
        };
        let note = if pin.withdrawn {
            " (withdrawn, not given to anybody)"
        } else {
            ""
        };
        text += &format!("  {}: {why}{note}\n", pin.site);
    }
    text
}

fn hosting_text(hosting: control::Hosting) -> String {
    let state = if hosting.enabled { "on" } else { "off" };
    format!(
        "Hosting for others is {state}: {} of {} bytes used, at most {} for each node.\n{}",
        hosting.used_bytes,
        hosting.quota_bytes,
        hosting.per_peer_bytes,
        pins_text(&hosting.sites)
    )
}

fn store_text(store: control::Store) -> String {
    format!(
        "{} bytes in {} blobs, {} of them kept for others.\n{}",
        store.bytes,
        store.blobs,
        store.hosted_bytes,
        pins_text(&store.pins)
    )
}

fn described(site: &control::Site) -> String {
    let mut notes: Vec<String> = Vec::new();
    match site.version {
        Some(version) => notes.push(format!("version {version}")),
        None => notes.push("no version here".to_owned()),
    }
    if site.own {
        notes.push("own".to_owned());
    }
    if site.sealed {
        notes.push("sealed".to_owned());
    }
    if site.withdrawn {
        notes.push("withdrawn".to_owned());
    }
    if !site.names.is_empty() {
        notes.push(format!("named {}", site.names.join(", ")));
    }
    let pin = match (site.version, &site.record) {
        (Some(version), Some(record)) if !site.withdrawn => {
            format!("  pin: {}\n", pin_text(version, record))
        }
        _ => String::new(),
    };
    format!(
        "{}\n  {} [{}]\n{pin}",
        site.site,
        plain(&site.title),
        notes.join("; ")
    )
}

/// A version of a site as `tur-names op … --pin` takes it.
pub(crate) fn pin_text(version: u64, record: &ContentId) -> String {
    format!("{version}:{record}")
}

fn sites_text(sites: control::Sites) -> String {
    if sites.sites.is_empty() {
        return "No site is known.\n".to_owned();
    }
    sites.sites.iter().map(described).collect()
}

fn replication_text(replication: control::Replication) -> String {
    format!(
        "{} copies asked for; {} hosts answered an audit within the last day{}.\n",
        replication.asked,
        replication.answered,
        if replication.own_copy {
            ", besides the copy on this computer"
        } else {
            ". The copy on this computer is NOT complete"
        }
    )
}

fn site_text(status: control::SiteStatus) -> String {
    let mut text = described(&status.site);
    if status.site.version.is_some() {
        text += &format!(
            "  {}, {} bytes stored, the records of {} versions\n",
            if status.complete {
                "complete"
            } else {
                "PARTS ARE MISSING"
            },
            status.stored_bytes,
            status.history
        );
    }
    if let Some(sealed) = &status.sealed {
        text += &cli_sealed::status_text(sealed);
    }
    text += &pins_text(&status.pins);
    if let Some(replication) = status.replication {
        text += &replication_text(replication);
    }
    for operation in &status.operations {
        text += &operation_text(operation);
    }
    text
}

fn operation_text(operation: &control::Operation) -> String {
    let kind = match operation.kind {
        control::Work::Publish => "publish",
        control::Work::Fetch => "fetch",
        control::Work::Export => "export",
        control::Work::Import => "import",
        control::Work::Open => "open",
    };
    let mut text = format!("Operation {}, {kind}", operation.id);
    if let Some(site) = &operation.site {
        text += &format!(" {site}");
    }
    match operation.state {
        control::Progress::Running => {
            text += ": running";
            match operation.total_bytes {
                Some(total) => {
                    text += &format!(
                        ", {} of {total} bytes in {} files",
                        operation.bytes, operation.files
                    );
                }
                None if operation.bytes > 0 => {
                    text += &format!(", {} bytes received", operation.bytes);
                }
                None => {}
            }
        }
        control::Progress::Done => {
            text += ": done";
            if let Some(version) = operation.version {
                text += &format!(", version {version}");
            }
        }
        control::Progress::Failed => {
            text += ": failed";
            if let Some(code) = &operation.code {
                text += &format!(", {code}");
            }
        }
    }
    text.push('\n');
    text
}

fn messages_text(messages: control::Messages) -> String {
    let mut text = String::new();
    for message in &messages.messages {
        text += &format!(
            "{} {} {}\n{}\n\n",
            message.from,
            message.sent_at,
            message.id,
            plain(&message.body)
        );
    }
    text += &format!("{} more messages.\n", messages.remaining);
    text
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
    fn the_daemon_takes_its_options() {
        let cli = Cli::try_parse_from([
            "tur-networkd",
            "run",
            "--state-dir",
            "/s",
            "--control",
            "/c/control.sock",
            "--bind",
            "127.0.0.1:0",
            "--gateway",
            "127.0.0.1:8088",
            "--relay-ca",
            "/r.pem",
            "--allow-loopback",
            "--names-ledger",
            "/g.json",
            "--names-witness",
            "--names-contact",
            "a@192.0.2.7:1",
            "--names-contact",
            "b@192.0.2.8:1",
        ])
        .expect("understood");
        assert_eq!(cli.control, Some(PathBuf::from("/c/control.sock")));
        let Command::Run(arguments) = cli.command else {
            panic!("another command");
        };
        assert_eq!(arguments.state_dir, Some(PathBuf::from("/s")));
        assert_eq!(arguments.bind, "127.0.0.1:0".parse().ok());
        assert_eq!(arguments.gateway, "127.0.0.1:8088".parse().ok());
        assert_eq!(arguments.relay_ca, Some(PathBuf::from("/r.pem")));
        assert!(arguments.allow_loopback);
        assert_eq!(arguments.names_ledger, Some(PathBuf::from("/g.json")));
        assert!(arguments.names_witness);
        assert_eq!(arguments.names_contact.len(), 2);
        assert_eq!(arguments.names_max_stale, None);
        assert!(!arguments.allow_root);
        assert!(!arguments.verbose_ids);
    }

    #[test]
    fn whoever_makes_a_witness_is_told_what_they_say_by_it() {
        let cli = Cli::try_parse_from([
            "tur-networkd",
            "names",
            "witness-init",
            "--names-ledger",
            "/g.json",
            "--state-dir",
            "/s",
        ])
        .expect("understood");
        let Command::Names {
            command: NamesCommand::WitnessInit(arguments),
        } = cli.command
        else {
            panic!("another command");
        };
        assert_eq!(arguments.names_ledger, PathBuf::from("/g.json"));
        assert_eq!(arguments.state_dir, Some(PathBuf::from("/s")));
        assert!(!arguments.allow_root);

        let help = Cli::try_parse_from(["tur-networkd", "names", "witness-init", "--help"])
            .expect_err("no command")
            .to_string();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            help.contains("this node has never voted on this ledger"),
            "{help}"
        );
        assert!(help.contains("can vote twice"), "{help}");
    }

    #[test]
    fn wrong_command_lines_are_refused() {
        for arguments in [
            vec!["tur-networkd"],
            vec!["tur-networkd", "run", "--bind", "nowhere"],
            vec!["tur-networkd", "invite"],
            vec!["tur-networkd", "invite", "--role", "peer", "--minutes", "0"],
            vec!["tur-networkd", "mailbox", "--limit", "1001"],
            vec!["tur-networkd", "run", "--gateway", "8088"],
            vec!["tur-networkd", "peer", "set", "x", "--abilities", "root"],
            vec!["tur-networkd", "hosting", "set", "--on", "--off"],
            vec!["tur-networkd", "run", "--names-witness"],
            vec!["tur-networkd", "run", "--names-contact", "x"],
            vec!["tur-networkd", "run", "--names-max-stale", "5"],
            vec!["tur-networkd", "names", "contact"],
            vec!["tur-networkd", "names", "witness-init"],
            vec!["tur-networkd", "names", "state", "export"],
            vec!["tur-networkd", "names", "resolve"],
            vec!["tur-networkd", "site", "publish", "/a"],
            vec!["tur-networkd", "site", "replicate", "x", "--copies", "33"],
            vec!["tur-networkd", "site", "share", "x"],
            vec!["tur-networkd", "site", "unshare", "x"],
            vec!["tur-networkd", "site", "open", "x"],
            vec!["tur-networkd", "site", "unpin"],
            // A key is no argument: every user of the computer can read those.
            vec!["tur-networkd", "site", "read-key", "take", "tur-read:x"],
            vec!["tur-networkd", "site", "read-key", "take", "-"],
            vec!["tur-networkd", "settings", "set", "enabled", "true"],
            vec!["tur-networkd", "settings", "set", "sealed_keys"],
        ] {
            assert!(Cli::try_parse_from(&arguments).is_err(), "{arguments:?}");
        }
    }

    #[test]
    fn what_cannot_be_undone_needs_a_word() {
        let unshare = |more: &[&str]| {
            let mut arguments = vec!["tur-networkd", "site", "unshare", "x", "--with", "y"];
            arguments.extend_from_slice(more);
            let cli = Cli::try_parse_from(arguments).expect("understood");
            let Command::Site {
                command: SiteCommand::Unshare(arguments),
            } = cli.command
            else {
                panic!("another command");
            };
            assert_eq!(arguments.node, "y");
            arguments.yes
        };
        assert!(!unshare(&[]));
        assert!(unshare(&["--yes"]));
        let take = ["tur-networkd", "site", "read-key", "take"];
        assert!(Cli::try_parse_from(take).is_ok());
    }

    #[test]
    fn the_abilities_are_a_list() {
        let cli = Cli::try_parse_from([
            "tur-networkd",
            "peer",
            "set",
            "x",
            "--abilities",
            "connect,blob-fetch",
            "--domain",
            "",
        ])
        .expect("understood");
        let Command::Peer {
            command: PeerCommand::Set(arguments),
        } = cli.command
        else {
            panic!("another command");
        };
        let expected = vec![Ability::Connect, Ability::BlobFetch];
        assert_eq!(arguments.abilities, Some(expected));
        assert_eq!(arguments.domain, Some(String::new()));
    }

    #[test]
    fn the_copies_are_told_in_the_right_words() {
        let text = replication_text(control::Replication {
            asked: 3,
            answered: 2,
            own_copy: true,
        });
        assert_eq!(
            text,
            "3 copies asked for; 2 hosts answered an audit within the last day, besides the copy \
             on this computer.\n"
        );
    }

    #[test]
    fn a_path_is_made_absolute_for_the_daemon() {
        assert_eq!(absolute(Path::new("/a/b")), Ok("/a/b".to_owned()));
        let relative = absolute(Path::new("a")).expect("absolute");
        assert!(relative.starts_with('/') && relative.ends_with("/a"));
    }

    /// With every feature this crate has, too.
    #[test]
    fn no_option_switches_the_check_of_certificates_off() {
        let command = Cli::command();
        let run = command.find_subcommand("run").expect("there is run");
        for argument in run.get_arguments() {
            let name = argument.get_id().as_str();
            for word in ["insecure", "testing", "verify", "relay_only"] {
                assert!(!name.contains(word), "{name}");
            }
        }
    }

    #[test]
    fn text_of_others_cannot_control_the_terminal() {
        assert_eq!(plain("a\u{1b}[2Jb\nc"), "a\u{fffd}[2Jb\nc");
    }
}
