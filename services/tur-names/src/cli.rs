// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The `tur-names` command line.
//!
//! Every command works on files and contacts no other computer:
//!
//! * `key new`, `key show`: an owner key.
//! * `genesis new`, `genesis show`: the document that defines a ledger.
//! * `op register`, `op set-target` and so on: build an operation, sign it and
//!   write it to a file. The epoch and version of the name are given, or read
//!   from a state snapshot.
//! * `op sign`: add the signature of another owner.
//! * `op show`: say in plain words what an operation does, who has signed it
//!   and who still has to. For an acceptance and with a saved state also which
//!   names below the name go along and which do not.
//! * `state show`, `state history`: look at a state snapshot.
//! * `codes`: the error-code registry.
//!
//! A command that builds or signs an operation prints what it does, with the
//! name and the whole key of everybody who gains something by it. It
//! has no effect before somebody hands the file to a witness, so there is time
//! to read it.
//!
//! Names are turned into lower case here and nowhere else.
//!
//! Exit status: 0 on success, 1 when a condition with an error code stopped
//! the command, 2 for a usage error.

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Args, Parser, Subcommand, ValueEnum};
use ring::rand::{SecureRandom, SystemRandom};
use serde::Serialize;
use tur_network::files::{FILE_MODE, write_atomic};
use tur_network::{ContentId, NodeId, SiteId};

use crate::SCHEMA_VERSION;
use crate::block::{Genesis, GenesisBody};
use crate::codes::{CodeEntry, NamesCode, NamesError, registry};
use crate::ids::{LedgerId, NameId, NoteHash, OpId, Salt};
use crate::name::Name;
use crate::op::{
    Action, Operation, Permission, Pin, Recovery, SignedOperation, SubnameMode, Target,
    TargetChoice, commitment, target_text,
};
use crate::owner::{OwnerKey, OwnerSpec, load_owner_key, write_new_owner_key};
use crate::parties::{Party, parties};
use crate::record::{HistoryEntry, Life, NameRecord};
use crate::snapshot::{ReadSnapshot, Snapshot};
use crate::state::{Below, DAY_MS};

/// One second in milliseconds.
const SECOND_MS: u64 = 1000;

/// One hour in milliseconds.
const HOUR_MS: u64 = 3_600_000;

/// The parsed command line.
#[derive(Debug, Parser)]
#[command(
    name = "tur-names",
    version,
    about = "TUR Naming System: keys, operations and saved states. This version works on local \
             files only and contacts no other computer."
)]
pub struct Cli {
    /// The command to run.
    #[command(subcommand)]
    pub command: Command,
    /// Print JSON instead of text
    #[arg(long, global = true)]
    pub json: bool,
}

/// The commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// The key of an owner of names
    Key {
        /// What to do.
        #[command(subcommand)]
        command: KeyCommand,
    },
    /// The document that defines a ledger
    Genesis {
        /// What to do.
        #[command(subcommand)]
        command: GenesisCommand,
    },
    /// Signed changes to a name
    Op {
        /// What to do.
        #[command(subcommand)]
        command: OpCommand,
    },
    /// A saved state of the ledger
    State {
        /// What to do.
        #[command(subcommand)]
        command: StateCommand,
    },
    /// List the error codes and what they mean
    Codes,
}

/// The commands under `key`.
#[derive(Debug, Subcommand)]
pub enum KeyCommand {
    /// Create a key. A file that exists is never replaced
    New {
        /// The new file
        file: PathBuf,
    },
    /// Show the public key in a file
    Show {
        /// The key file
        file: PathBuf,
    },
}

/// The commands under `genesis`.
#[derive(Debug, Subcommand)]
pub enum GenesisCommand {
    /// Write the document of a new ledger
    New(GenesisArgs),
    /// Show what a document says
    Show {
        /// The document
        file: PathBuf,
    },
}

/// Arguments of `genesis new`.
#[derive(Debug, Args)]
pub struct GenesisArgs {
    /// The node identifier of a witness; repeat it for each of them
    #[arg(long = "witness", value_name = "NODE", required = true)]
    pub witnesses: Vec<String>,
    /// A suffix under which anybody may register names, best one that ends
    /// with .alt; repeat it for more
    #[arg(long = "suffix", value_name = "SUFFIX", required = true)]
    pub suffixes: Vec<String>,
    /// The length of an epoch in milliseconds
    #[arg(long, value_name = "MS", default_value_t = 2000)]
    pub epoch_ms: u64,
    /// The most operations in one block
    #[arg(long, value_name = "N", default_value_t = 16)]
    pub max_ops: u32,
    /// How many names one key can announce in one day
    #[arg(long, value_name = "N", default_value_t = 5)]
    pub registrations_per_day: u32,
    /// The shortest delay of a recovery, in hours
    #[arg(long, value_name = "HOURS", default_value_t = 168)]
    pub min_recovery_hours: u64,
    /// The shortest time between announcing and registering a name, in seconds
    #[arg(long, value_name = "SECONDS", default_value_t = 60)]
    pub min_commit_seconds: u64,
    /// The longest time between announcing and registering a name, in hours
    #[arg(long, value_name = "HOURS", default_value_t = 24)]
    pub max_commit_hours: u64,
    /// For how long a name is registered, in days. A renewal adds as much
    #[arg(long, value_name = "DAYS", default_value_t = 365)]
    pub lifetime_days: u64,
    /// For how long after that only the owner can have a name again, in days
    #[arg(long, value_name = "DAYS", default_value_t = 30)]
    pub grace_days: u64,
    /// Words for people, and to tell this ledger from others
    #[arg(long, value_name = "TEXT", default_value = "")]
    pub note: String,
    /// The new file
    #[arg(long, value_name = "FILE")]
    pub out: PathBuf,
}

/// The arguments every new operation has.
#[derive(Debug, Args)]
pub struct Common {
    /// The name. For the commands on a name below, the name above
    #[arg(long, value_name = "NAME")]
    pub name: String,
    /// A key file to sign with; repeat it for several owners
    #[arg(long = "key", value_name = "FILE", required = true)]
    pub keys: Vec<PathBuf>,
    /// The new file for the operation
    #[arg(long, value_name = "FILE")]
    pub out: PathBuf,
    /// A saved state, to take the ledger, epoch and version from
    #[arg(long, value_name = "FILE")]
    pub state: Option<PathBuf>,
    /// The genesis document, if there is no saved state
    #[arg(long, value_name = "FILE", conflicts_with = "state")]
    pub genesis: Option<PathBuf>,
    /// The ownership epoch of the name, if there is no saved state
    #[arg(long, value_name = "N", conflicts_with = "state")]
    pub epoch: Option<u64>,
    /// The version of the record, if there is no saved state
    #[arg(long, value_name = "N", conflicts_with = "state")]
    pub record_version: Option<u64>,
    /// The last moment at which it may be recorded, in Unix milliseconds
    /// [default: in 24 hours]
    #[arg(long, value_name = "MS")]
    pub valid_until: Option<u64>,
}

/// An owner on the command line.
#[derive(Debug, Args)]
pub struct OwnerArgs {
    /// A key of the owner; repeat it for an owner of several keys
    #[arg(long, value_name = "OWNER-KEY", required = true)]
    pub to: Vec<String>,
    /// How many of the keys have to sign. Needed if there are several
    #[arg(long, value_name = "N")]
    pub threshold: Option<u8>,
}

/// What an administrator may do, on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub enum PermissionArg {
    /// Change the site the name shows
    Target,
    /// Create names one label below
    Subnames,
}

impl PermissionArg {
    fn permission(self) -> Permission {
        match self {
            PermissionArg::Target => Permission::Target,
            PermissionArg::Subnames => Permission::Subnames,
        }
    }
}

/// The commands under `op`.
#[derive(Debug, Subcommand)]
pub enum OpCommand {
    /// Announce a registration without saying which name. Keep the salt file
    /// secret, and register when the ledger has had this for long enough
    RegisterCommit {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The new file for the secret random part, needed to register
        #[arg(long, value_name = "FILE")]
        salt_file: PathBuf,
        /// A key of the owner, if not the keys that sign; repeat it for several
        #[arg(long = "to", value_name = "OWNER-KEY")]
        to: Vec<String>,
        /// How many of the keys have to sign. Needed if there are several
        #[arg(long, value_name = "N")]
        threshold: Option<u8>,
    },
    /// Register a name that was announced, with the same name and owner
    Register {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The file that `op register-commit` wrote
        #[arg(long, value_name = "FILE")]
        salt_file: PathBuf,
        /// A key of the owner, if not the keys that sign; repeat it for several
        #[arg(long = "to", value_name = "OWNER-KEY")]
        to: Vec<String>,
        /// How many of the keys have to sign. Needed if there are several
        #[arg(long, value_name = "N")]
        threshold: Option<u8>,
        /// The site the name shows
        #[arg(long, value_name = "SITE")]
        target: Option<String>,
        /// Show only this version of the site
        #[arg(long, value_name = "NUMBER:RECORD", requires = "target")]
        pin: Option<String>,
    },
    /// Change the site a name shows, or show none
    SetTarget {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The site
        #[arg(long, value_name = "SITE", required_unless_present = "none")]
        target: Option<String>,
        /// Show only this version of the site
        #[arg(long, value_name = "NUMBER:RECORD", conflicts_with = "none")]
        pin: Option<String>,
        /// Show no site
        #[arg(long, conflicts_with = "target")]
        none: bool,
    },
    /// Appoint an administrator
    SetAdmin {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The key of the administrator
        #[arg(long, value_name = "OWNER-KEY")]
        admin: String,
        /// What the administrator may do; repeat it for both
        #[arg(long = "may", value_enum, value_name = "PERMISSION", required = true)]
        permissions: Vec<PermissionArg>,
        /// The last moment of the appointment, in Unix milliseconds
        #[arg(long, value_name = "MS")]
        until: u64,
    },
    /// Dismiss an administrator
    RemoveAdmin {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The key of the administrator
        #[arg(long, value_name = "OWNER-KEY")]
        admin: String,
        /// The operation that appointed it, if there is no saved state
        #[arg(long, value_name = "ID")]
        appointment: Option<String>,
    },
    /// Choose who can recover a name if its key is lost, or nobody
    SetRecovery {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// A recovery key; repeat it for several
        #[arg(
            long = "by",
            value_name = "OWNER-KEY",
            required_unless_present = "none"
        )]
        by: Vec<String>,
        /// How many of the recovery keys have to sign
        #[arg(long, value_name = "N")]
        threshold: Option<u8>,
        /// How long the owner has to cancel a recovery, in hours
        #[arg(long, value_name = "HOURS", default_value_t = 168)]
        delay_hours: u64,
        /// How long offers, new keys and changes of the recovery wait, so that
        /// the recovery keys can veto them, in hours
        #[arg(long, value_name = "HOURS", default_value_t = 0)]
        guard_hours: u64,
        /// To cancel a recovery takes the recovery keys as well. Then a thief
        /// with your key cannot stop it, and neither can you alone
        #[arg(long)]
        owner_cannot_cancel: bool,
        /// Nobody can recover the name
        #[arg(long, conflicts_with = "by")]
        none: bool,
    },
    /// Take other keys as the same owner. Administrators and recovery stay.
    /// The new keys have to sign the file as well (`op sign`)
    RotateOwner {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The new keys.
        #[command(flatten)]
        new_owner: OwnerArgs,
    },
    /// Offer a name to a new owner. It stays yours until they accept
    TransferStart {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The recipient.
        #[command(flatten)]
        recipient: OwnerArgs,
        /// How long the recipient has to accept, in hours
        #[arg(long, value_name = "HOURS", default_value_t = 168)]
        expires_hours: u64,
        /// The site the name shows does not go along
        #[arg(long)]
        without_target: bool,
        /// The hash of an agreement about what goes along with the name
        #[arg(long, value_name = "HASH")]
        note_hash: Option<String>,
    },
    /// Accept a name that is offered to you
    TransferAccept {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The transfer, if there is no saved state
        #[arg(long, value_name = "ID")]
        transfer: Option<String>,
        /// Show this site from now on
        #[arg(long, value_name = "SITE", conflicts_with = "clear_target")]
        target: Option<String>,
        /// Show only this version of the site, be it the old one or --target
        #[arg(long, value_name = "NUMBER:RECORD", conflicts_with = "clear_target")]
        pin: Option<String>,
        /// Show no site from now on
        #[arg(long)]
        clear_target: bool,
    },
    /// Withdraw an offer
    TransferCancel {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The transfer, if there is no saved state
        #[arg(long, value_name = "ID")]
        transfer: Option<String>,
    },
    /// Decline a name that is offered to you
    TransferDecline {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The transfer, if there is no saved state
        #[arg(long, value_name = "ID")]
        transfer: Option<String>,
    },
    /// Start the recovery of a name with its recovery keys. The new owner has
    /// to sign the file as well (`op sign`)
    RecoveryStart {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// Who is to own the name.
        #[command(flatten)]
        new_owner: OwnerArgs,
    },
    /// Stop a recovery, as the owner
    RecoveryCancel {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The operation that started the recovery, if there is no saved state
        #[arg(long, value_name = "ID")]
        recovery: Option<String>,
    },
    /// Keep a name for one lifetime more, in the last third of its lifetime or
    /// in the grace period
    Renew {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
    },
    /// Finish a recovery when its delay is over
    RecoveryFinish {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The operation that started the recovery, if there is no saved state
        #[arg(long, value_name = "ID")]
        recovery: Option<String>,
    },
    /// Let a change that waited for the guard time take effect, as the owner
    GuardFinish {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The operation that asked for the change, if there is no saved state
        #[arg(long, value_name = "ID")]
        change: Option<String>,
    },
    /// Stop a change that waits for the guard time, with the recovery keys or
    /// as the owner
    GuardVeto {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The operation that asked for the change, if there is no saved state
        #[arg(long, value_name = "ID")]
        change: Option<String>,
    },
    /// Create a name one label below. With --to it belongs to somebody else
    /// for good; otherwise it stays part of the name above
    SubnameCreate {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The whole new name
        #[arg(long, value_name = "NAME")]
        child: String,
        /// A key that may change the site the new name shows
        #[arg(long, value_name = "OWNER-KEY", conflicts_with = "to")]
        manager: Option<String>,
        /// A key of the independent owner; repeat it for several
        #[arg(long = "to", value_name = "OWNER-KEY")]
        to: Vec<String>,
        /// How many of the owner's keys have to sign
        #[arg(long, value_name = "N", requires = "to")]
        threshold: Option<u8>,
    },
    /// Remove a name below that is part of this one
    SubnameRemove {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The whole name below
        #[arg(long, value_name = "NAME")]
        child: String,
    },
    /// Make a name below independent, for good
    SubnameRelease {
        /// What every operation has.
        #[command(flatten)]
        common: Common,
        /// The whole name below
        #[arg(long, value_name = "NAME")]
        child: String,
    },
    /// Add the signature of another owner to an operation. Read what it does
    /// first, with `op show`
    Sign {
        /// The file with the operation, which is replaced
        file: PathBuf,
        /// The key file to sign with
        #[arg(long = "key", value_name = "FILE")]
        key: PathBuf,
    },
    /// Show what an operation does, who signed it and who still has to
    Show {
        /// The file with the operation
        file: PathBuf,
        /// A saved state, to tell who the owner of the name is
        #[arg(long, value_name = "FILE")]
        state: Option<PathBuf>,
    },
}

/// The commands under `state`.
#[derive(Debug, Subcommand)]
pub enum StateCommand {
    /// Show all names, or everything about one
    Show {
        /// The saved state
        file: PathBuf,
        /// One name
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
    },
    /// Show what happened to a name
    History {
        /// The saved state
        file: PathBuf,
        /// The name
        #[arg(long, value_name = "NAME")]
        name: String,
    },
}

/// Why a command failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// A condition with a registered error code.
    Coded(NamesError),
    /// The command line asked for something that makes no sense.
    Usage(String),
    /// The result could not be written.
    Output(String),
}

impl Failure {
    /// The process exit status for this failure.
    pub fn exit_status(&self) -> u8 {
        match self {
            Failure::Usage(_) => 2,
            Failure::Coded(_) | Failure::Output(_) => 1,
        }
    }
}

impl From<NamesError> for Failure {
    fn from(error: NamesError) -> Failure {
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
            Failure::Output(message) => write!(f, "error: cannot write output: {message}"),
        }
    }
}

#[derive(Serialize)]
struct KeyReport {
    schema_version: u32,
    kind: &'static str,
    key: OwnerKey,
    fingerprint: String,
    spoken: String,
}

#[derive(Serialize)]
struct GenesisReport<'a> {
    schema_version: u32,
    kind: &'static str,
    ledger: LedgerId,
    note: &'a str,
    witnesses: &'a [NodeId],
    quorum: usize,
    tolerated: usize,
    epoch_ms: u64,
    open_suffixes: &'a [String],
    max_ops: u32,
    max_registrations_per_key_per_day: u32,
    min_recovery_delay_ms: u64,
    min_commit_age_ms: u64,
    max_commit_age_ms: u64,
    name_lifetime_ms: u64,
    grace_ms: u64,
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct OperationReport<'a> {
    schema_version: u32,
    kind: &'static str,
    id: OpId,
    word: &'static str,
    operation: &'a Operation,
    description: Vec<String>,
    signers: &'a [OwnerKey],
    parties: Vec<Party>,
    /// For an acceptance and with a saved state only.
    #[serde(skip_serializing_if = "Option::is_none")]
    below: Option<BelowReport<'a>>,
}

#[derive(Serialize)]
struct NameLine<'a> {
    id: NameId,
    name: &'a Name,
    owner: &'a OwnerSpec,
    epoch: u64,
    version: u64,
    target: Option<Target>,
}

#[derive(Serialize)]
struct NamesReport<'a> {
    schema_version: u32,
    kind: &'static str,
    ledger: LedgerId,
    height: u64,
    at: u64,
    names: Vec<NameLine<'a>>,
}

#[derive(Serialize)]
struct RecordReport<'a> {
    schema_version: u32,
    kind: &'static str,
    ledger: LedgerId,
    height: u64,
    at: u64,
    record: &'a NameRecord,
    below: BelowReport<'a>,
}

/// The names below a name. A transfer includes only the first list.
#[derive(Serialize)]
struct BelowReport<'a> {
    included: Vec<NameLine<'a>>,
    not_included: Vec<NameLine<'a>>,
}

#[derive(Serialize)]
struct HistoryReport<'a> {
    schema_version: u32,
    kind: &'static str,
    ledger: LedgerId,
    name: &'a Name,
    history: &'a [HistoryEntry],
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

fn dispatch(cli: &Cli, out: &mut dyn Write) -> Result<(), Failure> {
    let json = cli.json;
    match &cli.command {
        Command::Key { command } => match command {
            KeyCommand::New { file } => {
                let secret = write_new_owner_key(file, random_bytes()?)?;
                print_key(secret.key(), json, out)
            }
            KeyCommand::Show { file } => print_key(load_owner_key(file)?.key(), json, out),
        },
        Command::Genesis { command } => match command {
            GenesisCommand::New(args) => genesis_new(args, json, out),
            GenesisCommand::Show { file } => {
                print_genesis(&Genesis::parse(&read_text(file)?)?, json, out)
            }
        },
        Command::Op { command } => op(command, json, out),
        Command::State { command } => match command {
            StateCommand::Show { file, name } => state_show(file, name.as_deref(), json, out),
            StateCommand::History { file, name } => state_history(file, name, json, out),
        },
        Command::Codes => codes(json, out),
    }
}

// ----- Helpers ----------------------------------------------------------

fn output(error: &std::io::Error) -> Failure {
    Failure::Output(error.to_string())
}

fn print_json<T: Serialize>(report: &T, out: &mut dyn Write) -> Result<(), Failure> {
    let text =
        serde_json::to_string_pretty(report).map_err(|error| Failure::Output(error.to_string()))?;
    writeln!(out, "{text}").map_err(|error| output(&error))
}

fn print_lines(lines: &[String], out: &mut dyn Write) -> Result<(), Failure> {
    for line in lines {
        writeln!(out, "{line}").map_err(|error| output(&error))?;
    }
    Ok(())
}

fn read_text(path: &Path) -> Result<String, NamesError> {
    fs::read_to_string(path).map_err(|error| {
        NamesError::new(
            NamesCode::FileUnreadable,
            format!("cannot read {}: {error}", path.display()),
        )
    })
}

/// Writes a new file. One that exists is left alone.
fn write_new(path: &Path, text: &str) -> Result<(), NamesError> {
    write_new_as(path, text, 0o644)
}

fn write_new_as(path: &Path, text: &str, mode: u32) -> Result<(), NamesError> {
    let unwritable = |reason: String| {
        NamesError::new(
            NamesCode::FileUnwritable,
            format!("cannot write {}: {reason}", path.display()),
        )
    };
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)
        .map_err(|error| unwritable(error.to_string()))?;
    file.write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|error| unwritable(error.to_string()))
}

fn random_bytes() -> Result<[u8; 32], NamesError> {
    let mut seed = [0u8; 32];
    SystemRandom::new().fill(&mut seed).map_err(|_| {
        NamesError::new(
            NamesCode::RandomUnavailable,
            "the random generator of the system reported an error",
        )
    })?;
    Ok(seed)
}

/// The time in Unix milliseconds.
fn now_ms() -> Result<u64, Failure> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| u64::try_from(elapsed.as_millis()).ok())
        .ok_or_else(|| Failure::Usage("the clock of this computer is wrong".to_owned()))
}

/// A time some hours from now, in Unix milliseconds.
fn in_hours(hours: u64) -> Result<u64, Failure> {
    Ok(now_ms()?.saturating_add(hours.saturating_mul(HOUR_MS)))
}

fn parse_name(text: &str) -> Result<Name, NamesError> {
    Name::parse(&text.to_ascii_lowercase())
}

fn parse_site(text: &str) -> Result<SiteId, Failure> {
    text.parse::<SiteId>()
        .map_err(|error| Failure::Usage(format!("not a site: {}", error.detail)))
}

/// A version of a site, as `NUMBER:RECORD`.
fn parse_pin(text: &str) -> Result<Pin, Failure> {
    let pin = text.split_once(':').and_then(|(seq, record)| {
        Some(Pin {
            seq: seq.parse::<u64>().ok()?,
            record_id: record.parse::<ContentId>().ok()?,
        })
    });
    pin.ok_or_else(|| {
        Failure::Usage("a version is its number, a colon and the record's identifier".to_owned())
    })
}

fn parse_target(site: Option<&str>, pin: Option<&str>) -> Result<Option<Target>, Failure> {
    let pin = pin.map(parse_pin).transpose()?;
    let site = site.map(parse_site).transpose()?;
    Ok(site.map(|site| Target { site, pin }))
}

/// The owner of a new name: the keys that were given, or else those that sign.
fn new_owner(common: &Common, to: &[String], threshold: Option<u8>) -> Result<OwnerSpec, Failure> {
    if !to.is_empty() {
        return parse_owner(to, threshold);
    }
    let mut keys: Vec<OwnerKey> = Vec::new();
    for path in &common.keys {
        keys.push(load_owner_key(path)?.key());
    }
    owner_of(keys, threshold)
}

/// An owner of these keys. One key needs no threshold; for several the person
/// has to say how many must sign.
fn parse_owner(keys: &[String], threshold: Option<u8>) -> Result<OwnerSpec, Failure> {
    let keys = keys
        .iter()
        .map(|key| key.parse::<OwnerKey>())
        .collect::<Result<Vec<OwnerKey>, NamesError>>()?;
    owner_of(keys, threshold)
}

fn owner_of(keys: Vec<OwnerKey>, threshold: Option<u8>) -> Result<OwnerSpec, Failure> {
    let threshold = match threshold {
        Some(threshold) => threshold,
        None if keys.len() == 1 => 1,
        None => {
            return Err(Failure::Usage(
                "with several keys, --threshold has to say how many must sign".to_owned(),
            ));
        }
    };
    Ok(OwnerSpec::new(keys, threshold)?)
}

fn read_operation(path: &Path) -> Result<SignedOperation, NamesError> {
    serde_json::from_str(&read_text(path)?).map_err(|error| {
        NamesError::new(
            NamesCode::OpMalformed,
            format!(
                "{} is not an operation (line {}, column {})",
                path.display(),
                error.line(),
                error.column()
            ),
        )
    })
}

fn operation_text(operation: &SignedOperation) -> Result<String, NamesError> {
    let mut text = serde_json::to_string_pretty(operation).map_err(|_| {
        NamesError::new(
            NamesCode::OpMalformed,
            "the operation is not expressible as JSON",
        )
    })?;
    text.push('\n');
    Ok(text)
}

// ----- key and genesis --------------------------------------------------

fn print_key(key: OwnerKey, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let report = KeyReport {
        schema_version: SCHEMA_VERSION,
        kind: "owner-key",
        key,
        fingerprint: key.fingerprint(),
        spoken: key.spoken(),
    };
    if json {
        return print_json(&report, out);
    }
    let lines = [
        format!("Owner key:   {}", report.key),
        format!("Fingerprint: {}", report.fingerprint),
        format!("Spoken:      {}", report.spoken),
    ];
    print_lines(&lines, out)
}

fn genesis_new(args: &GenesisArgs, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let mut witnesses: Vec<NodeId> = Vec::new();
    for text in &args.witnesses {
        let node = text
            .parse::<NodeId>()
            .map_err(|error| Failure::Usage(format!("not a witness: {}", error.detail)))?;
        witnesses.push(node);
    }
    let genesis = Genesis::create(GenesisBody {
        note: args.note.clone(),
        witnesses,
        epoch_ms: args.epoch_ms,
        open_suffixes: args.suffixes.clone(),
        max_ops: args.max_ops,
        max_registrations_per_key_per_day: args.registrations_per_day,
        min_recovery_delay_ms: args.min_recovery_hours.saturating_mul(HOUR_MS),
        min_commit_age_ms: args.min_commit_seconds.saturating_mul(SECOND_MS),
        max_commit_age_ms: args.max_commit_hours.saturating_mul(HOUR_MS),
        name_lifetime_ms: args.lifetime_days.saturating_mul(DAY_MS),
        grace_ms: args.grace_days.saturating_mul(DAY_MS),
    })?;
    write_new(&args.out, genesis.text())?;
    print_genesis(&genesis, json, out)
}

/// What somebody should know before they use a ledger.
fn genesis_warnings(genesis: &Genesis) -> Vec<String> {
    let mut warnings: Vec<String> = Vec::new();
    for suffix in &genesis.body().open_suffixes {
        if suffix != "alt" && !suffix.ends_with(".alt") {
            warnings.push(format!(
                "WARNING: names under .{suffix} can be names of the internet as well, now or one \
                 day. They would belong to somebody else there, and people would be misled. Only \
                 a suffix that ends with .alt can never collide (RFC 9476)."
            ));
        }
    }
    if genesis.tolerated() == 0 {
        warnings.push("WARNING: with fewer than 4 witnesses, none may be dishonest.".to_owned());
    }
    warnings
}

fn print_genesis(genesis: &Genesis, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let body = genesis.body();
    if json {
        let report = GenesisReport {
            schema_version: SCHEMA_VERSION,
            kind: "genesis",
            ledger: genesis.ledger(),
            note: &body.note,
            witnesses: &body.witnesses,
            quorum: genesis.quorum(),
            tolerated: genesis.tolerated(),
            epoch_ms: body.epoch_ms,
            open_suffixes: &body.open_suffixes,
            max_ops: body.max_ops,
            max_registrations_per_key_per_day: body.max_registrations_per_key_per_day,
            min_recovery_delay_ms: body.min_recovery_delay_ms,
            min_commit_age_ms: body.min_commit_age_ms,
            max_commit_age_ms: body.max_commit_age_ms,
            name_lifetime_ms: body.name_lifetime_ms,
            grace_ms: body.grace_ms,
            warnings: genesis_warnings(genesis),
        };
        return print_json(&report, out);
    }
    let mut lines = vec![
        format!("Ledger: {}", genesis.ledger()),
        format!("Note: {}", body.note.escape_debug()),
        format!("Epoch: {} milliseconds", body.epoch_ms),
        format!("Open suffixes: {}", body.open_suffixes.join(", ")),
        format!("Operations in a block: at most {}", body.max_ops),
        format!(
            "Announcements by one key in a day: at most {}",
            body.max_registrations_per_key_per_day
        ),
        format!(
            "From announcing a name to registering it: {} to {} milliseconds",
            body.min_commit_age_ms, body.max_commit_age_ms
        ),
        format!(
            "Lifetime of a name: {} milliseconds, and {} more for its owner to renew it",
            body.name_lifetime_ms, body.grace_ms
        ),
        format!(
            "Delay of a recovery: at least {} milliseconds",
            body.min_recovery_delay_ms
        ),
        format!(
            "Witnesses: {}, of which {} have to agree and {} may be dishonest or absent",
            body.witnesses.len(),
            genesis.quorum(),
            genesis.tolerated()
        ),
    ];
    lines.extend(body.witnesses.iter().map(|witness| format!("  {witness}")));
    lines.push(
        "The witnesses never change. Names here have nothing to do with names of the internet, \
         even if they look the same."
            .to_owned(),
    );
    lines.append(&mut genesis_warnings(genesis));
    print_lines(&lines, out)
}

// ----- op ---------------------------------------------------------------

/// Where an operation applies: from a saved state, or from the arguments.
struct Place {
    name: Name,
    ledger: LedgerId,
    epoch: u64,
    version: u64,
    /// How long an announcement counts on this ledger.
    longest_commit_ms: u64,
    snapshot: Option<ReadSnapshot>,
}

impl Place {
    /// The guarded change that is meant: the one given, or the waiting one.
    fn guarded(&self, given: Option<&str>) -> Result<OpId, Failure> {
        if let Some(text) = given {
            return Ok(text.parse::<OpId>()?);
        }
        let Some(snapshot) = &self.snapshot else {
            return Err(Failure::Usage(
                "--change is needed if there is no --state".to_owned(),
            ));
        };
        let record = snapshot.state.record(&self.name);
        match record.and_then(|record| record.pending_guarded.as_ref()) {
            Some(guarded) => Ok(guarded.id),
            None => Err(NamesError::new(
                NamesCode::GuardNotPending,
                format!("no change of {} waits", self.name),
            )
            .into()),
        }
    }

    /// The recovery that is meant: the one given, or the pending one.
    fn recovery(&self, given: Option<&str>) -> Result<OpId, Failure> {
        if let Some(text) = given {
            return Ok(text.parse::<OpId>()?);
        }
        let Some(snapshot) = &self.snapshot else {
            return Err(Failure::Usage(
                "--recovery is needed if there is no --state".to_owned(),
            ));
        };
        let record = snapshot.state.record(&self.name);
        match record.and_then(|record| record.pending_recovery.as_ref()) {
            Some(recovery) => Ok(recovery.id),
            None => Err(NamesError::new(
                NamesCode::RecoveryNotPending,
                format!("no recovery of {} is pending", self.name),
            )
            .into()),
        }
    }

    /// The appointment that is meant: the one given, or the present one of the
    /// administrator.
    fn appointment(&self, key: &OwnerKey, given: Option<&str>) -> Result<OpId, Failure> {
        if let Some(text) = given {
            return Ok(text.parse::<OpId>()?);
        }
        let Some(snapshot) = &self.snapshot else {
            return Err(Failure::Usage(
                "--appointment is needed if there is no --state".to_owned(),
            ));
        };
        let record = snapshot.state.record(&self.name);
        match record.and_then(|record| record.admin(key)) {
            Some(admin) => Ok(admin.appointed_by),
            None => Err(NamesError::new(
                NamesCode::AdminUnknown,
                format!("{key} is no administrator of {}", self.name),
            )
            .into()),
        }
    }

    /// The transfer that is meant: the one given, or the pending one.
    fn transfer(&self, given: Option<&str>) -> Result<OpId, Failure> {
        if let Some(text) = given {
            return Ok(text.parse::<OpId>()?);
        }
        let Some(snapshot) = &self.snapshot else {
            return Err(Failure::Usage(
                "--transfer is needed if there is no --state".to_owned(),
            ));
        };
        let pending = snapshot
            .state
            .record(&self.name)
            .and_then(|record| record.pending_transfer.as_ref());
        match pending {
            Some(transfer) => Ok(transfer.id),
            None => Err(Failure::Coded(NamesError::new(
                NamesCode::TransferNone,
                format!("{} is not offered to anybody", self.name),
            ))),
        }
    }
}

/// What of the record an operation is bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bound {
    /// Nothing: there is no record yet.
    New,
    /// The ownership epoch: what states no version.
    Epoch,
    /// The ownership epoch and the version.
    Version,
}

fn place(common: &Common, bound: Bound) -> Result<Place, Failure> {
    let name = parse_name(&common.name)?;
    if let Some(path) = &common.state {
        let snapshot = Snapshot::read(&read_text(path)?)?;
        let (epoch, version) = if bound == Bound::New {
            (0, 0)
        } else {
            // An offer may have run out of time since the last block.
            let now = now_ms()?.max(snapshot.at);
            let next = snapshot.state.next_position(&name, now);
            let (epoch, version) = next.ok_or_else(|| {
                NamesError::new(
                    NamesCode::NameUnknown,
                    format!("{name} is not in {}", path.display()),
                )
            })?;
            (epoch, if bound == Bound::Epoch { 0 } else { version })
        };
        return Ok(Place {
            name,
            ledger: snapshot.state.ledger(),
            epoch,
            version,
            longest_commit_ms: snapshot.genesis.body().max_commit_age_ms,
            snapshot: Some(snapshot),
        });
    }
    let Some(path) = &common.genesis else {
        return Err(Failure::Usage(
            "either --state or --genesis is needed".to_owned(),
        ));
    };
    let genesis = Genesis::parse(&read_text(path)?)?;
    let (epoch, version) = match (bound, common.epoch, common.record_version) {
        (Bound::New, _, _) => (0, 0),
        (Bound::Epoch, Some(epoch), _) => (epoch, 0),
        (Bound::Version, Some(epoch), Some(version)) => (epoch, version),
        (Bound::Epoch, None, _) => {
            return Err(Failure::Usage(
                "without --state, --epoch is needed".to_owned(),
            ));
        }
        (Bound::Version, _, _) => {
            return Err(Failure::Usage(
                "without --state, --epoch and --record-version are needed".to_owned(),
            ));
        }
    };
    Ok(Place {
        name,
        ledger: genesis.ledger(),
        epoch,
        version,
        longest_commit_ms: genesis.body().max_commit_age_ms,
        snapshot: None,
    })
}

fn build(
    common: &Common,
    place: Place,
    action: Action,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let valid_until = match (common.valid_until, &action) {
        (Some(time), _) => time,
        // The ledger takes no announcement that is valid for much longer than
        // it counts.
        (None, Action::RegisterCommit { .. }) => {
            now_ms()?.saturating_add(place.longest_commit_ms.min(24 * HOUR_MS))
        }
        (None, _) => in_hours(24)?,
    };
    let name = match &action {
        // It would be pointless to hide the name and state it as well.
        Action::RegisterCommit { .. } => None,
        _ => Some(place.name),
    };
    let operation = Operation {
        ledger: place.ledger,
        name,
        epoch: place.epoch,
        version: place.version,
        valid_until,
        action,
    };
    let mut secrets = Vec::new();
    for path in &common.keys {
        secrets.push(load_owner_key(path)?);
    }
    let signers: Vec<_> = secrets.iter().collect();
    let signed = SignedOperation::sign(&operation, &signers)?;
    write_new(&common.out, &operation_text(&signed)?)?;
    print_operation(&signed, place.snapshot.as_ref(), json, out)
}

fn print_operation(
    signed: &SignedOperation,
    snapshot: Option<&ReadSnapshot>,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let verified = signed.verify()?;
    let operation = verified.operation();
    if let Some(snapshot) = snapshot
        && snapshot.state.ledger() != operation.ledger
    {
        return Err(NamesError::new(
            NamesCode::OpWrongLedger,
            "the saved state is of another ledger",
        )
        .into());
    }
    let record = snapshot
        .zip(operation.name.as_ref())
        .and_then(|(snapshot, name)| snapshot.state.record(name));
    let parties = parties(&verified, record);
    // Whoever accepts a name has to know what comes with it and what not.
    let accepts = matches!(operation.action, Action::TransferAccept { .. });
    let below = snapshot
        .zip(operation.name.as_ref())
        .filter(|_| accepts)
        .map(|(snapshot, name)| snapshot.state.below(name));
    if json {
        let report = OperationReport {
            schema_version: SCHEMA_VERSION,
            kind: "operation",
            id: verified.id(),
            word: operation.action.word(),
            operation,
            description: operation.action.describe(),
            signers: verified.signers(),
            parties,
            below: below.as_ref().map(below_report),
        };
        return print_json(&report, out);
    }
    let mut lines = vec![
        format!("Operation: {}", verified.id()),
        operation.to_string(),
        "signed by:".to_owned(),
    ];
    for signer in verified.signers() {
        lines.push(format!("  {}", signer.describe()));
    }
    for party in &parties {
        lines.extend(party.describe());
    }
    if let Some(below) = &below {
        lines.extend(below_lines(below));
    } else if accepts {
        lines.push(
            "Some names below it may belong to others and not go along. A saved state tells \
             (--state)."
                .to_owned(),
        );
    }
    lines.push(
        "The signatures are good. Whether these keys may do this is decided by the ledger."
            .to_owned(),
    );
    print_lines(&lines, out)
}

fn op(command: &OpCommand, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let (common, place, action) = match command {
        OpCommand::Sign { file, key } => {
            let mut signed = read_operation(file)?;
            signed.verify()?;
            signed.add_signature(&load_owner_key(key)?)?;
            // A bare file name has no directory, and the writer needs one.
            let path = match file.parent() {
                Some(directory) if directory.as_os_str().is_empty() => Path::new(".").join(file),
                _ => file.clone(),
            };
            write_atomic(&path, &operation_text(&signed)?)
                .map_err(|error| NamesError::from_network(NamesCode::FileUnwritable, &error))?;
            return print_operation(&signed, None, json, out);
        }
        OpCommand::Show { file, state } => {
            let snapshot = match state {
                Some(path) => Some(Snapshot::read(&read_text(path)?)?),
                None => None,
            };
            return print_operation(&read_operation(file)?, snapshot.as_ref(), json, out);
        }
        OpCommand::RegisterCommit {
            common,
            salt_file,
            to,
            threshold,
        } => {
            let place = place(common, Bound::New)?;
            let owner = new_owner(common, to, *threshold)?;
            let salt = Salt::from_bytes(random_bytes()?);
            // Before the operation: without the salt that would be worthless.
            write_new_as(salt_file, &format!("{salt}\n"), FILE_MODE)?;
            let commitment = commitment(&place.ledger, &place.name, &owner, &salt);
            (common, place, Action::RegisterCommit { commitment })
        }
        OpCommand::Register {
            common,
            salt_file,
            to,
            threshold,
            target,
            pin,
        } => {
            let action = Action::Register {
                owner: new_owner(common, to, *threshold)?,
                target: parse_target(target.as_deref(), pin.as_deref())?,
                salt: read_text(salt_file)?.trim_end().parse::<Salt>()?,
            };
            (common, place(common, Bound::New)?, action)
        }
        OpCommand::SetTarget {
            common,
            target,
            pin,
            ..
        } => {
            let target = parse_target(target.as_deref(), pin.as_deref())?;
            let action = Action::SetTarget { target };
            (common, place(common, Bound::Version)?, action)
        }
        OpCommand::SetAdmin {
            common,
            admin,
            permissions,
            until,
        } => {
            let mut permissions: Vec<Permission> =
                permissions.iter().map(|one| one.permission()).collect();
            permissions.sort_unstable();
            permissions.dedup();
            let action = Action::SetAdmin {
                key: admin.parse::<OwnerKey>()?,
                permissions,
                until: *until,
            };
            (common, place(common, Bound::Version)?, action)
        }
        OpCommand::RemoveAdmin {
            common,
            admin,
            appointment,
        } => {
            let key = admin.parse::<OwnerKey>()?;
            let place = place(common, Bound::Epoch)?;
            let appointment = place.appointment(&key, appointment.as_deref())?;
            (common, place, Action::RemoveAdmin { key, appointment })
        }
        OpCommand::SetRecovery {
            common,
            by,
            threshold,
            delay_hours,
            guard_hours,
            owner_cannot_cancel,
            none,
        } => {
            let recovery = if *none {
                None
            } else {
                Some(Recovery {
                    by: parse_owner(by, *threshold)?,
                    delay_ms: delay_hours.saturating_mul(HOUR_MS),
                    owner_can_cancel: !*owner_cannot_cancel,
                    guard_ms: guard_hours.saturating_mul(HOUR_MS),
                })
            };
            let action = Action::SetRecovery { recovery };
            (common, place(common, Bound::Version)?, action)
        }
        OpCommand::RotateOwner { common, new_owner } => {
            let new_owner = parse_owner(&new_owner.to, new_owner.threshold)?;
            let action = Action::RotateOwner { new_owner };
            (common, place(common, Bound::Version)?, action)
        }
        OpCommand::TransferStart {
            common,
            recipient,
            expires_hours,
            without_target,
            note_hash,
        } => {
            let note_hash = note_hash
                .as_deref()
                .map(|text| text.parse::<NoteHash>())
                .transpose()?;
            let action = Action::TransferStart {
                to: parse_owner(&recipient.to, recipient.threshold)?,
                keep_target: !*without_target,
                expires_at: in_hours(*expires_hours)?,
                note_hash,
            };
            (common, place(common, Bound::Version)?, action)
        }
        OpCommand::TransferAccept {
            common,
            transfer,
            target,
            pin,
            clear_target,
        } => {
            let place = place(common, Bound::Epoch)?;
            let transfer = place.transfer(transfer.as_deref())?;
            let target = match (parse_target(target.as_deref(), pin.as_deref())?, pin) {
                (Some(target), _) => TargetChoice::Set(target),
                (None, Some(pin)) => TargetChoice::KeepPinned(parse_pin(pin)?),
                (None, None) if *clear_target => TargetChoice::Clear,
                (None, None) => TargetChoice::Keep,
            };
            (common, place, Action::TransferAccept { transfer, target })
        }
        OpCommand::TransferCancel { common, transfer } => {
            let place = place(common, Bound::Epoch)?;
            let transfer = place.transfer(transfer.as_deref())?;
            (common, place, Action::TransferCancel { transfer })
        }
        OpCommand::TransferDecline { common, transfer } => {
            let place = place(common, Bound::Epoch)?;
            let transfer = place.transfer(transfer.as_deref())?;
            (common, place, Action::TransferDecline { transfer })
        }
        OpCommand::RecoveryStart { common, new_owner } => {
            let new_owner = parse_owner(&new_owner.to, new_owner.threshold)?;
            let action = Action::RecoveryStart { new_owner };
            (common, place(common, Bound::Epoch)?, action)
        }
        OpCommand::Renew { common } => (common, place(common, Bound::Version)?, Action::Renew),
        OpCommand::RecoveryCancel { common, recovery } => {
            let place = place(common, Bound::Epoch)?;
            let recovery = place.recovery(recovery.as_deref())?;
            (common, place, Action::RecoveryCancel { recovery })
        }
        OpCommand::RecoveryFinish { common, recovery } => {
            let place = place(common, Bound::Epoch)?;
            let recovery = place.recovery(recovery.as_deref())?;
            (common, place, Action::RecoveryFinish { recovery })
        }
        OpCommand::GuardFinish { common, change } => {
            let place = place(common, Bound::Epoch)?;
            let change = place.guarded(change.as_deref())?;
            (common, place, Action::GuardFinish { change })
        }
        OpCommand::GuardVeto { common, change } => {
            let place = place(common, Bound::Epoch)?;
            let change = place.guarded(change.as_deref())?;
            (common, place, Action::GuardVeto { change })
        }
        OpCommand::SubnameCreate {
            common,
            child,
            manager,
            to,
            threshold,
        } => {
            let mode = if to.is_empty() {
                let manager = manager
                    .as_deref()
                    .map(|text| text.parse::<OwnerKey>())
                    .transpose()?;
                SubnameMode::Delegated { manager }
            } else {
                SubnameMode::Independent {
                    owner: parse_owner(to, *threshold)?,
                }
            };
            let child = parse_name(child)?;
            let action = Action::SubnameCreate { child, mode };
            (common, place(common, Bound::Version)?, action)
        }
        OpCommand::SubnameRemove { common, child } => {
            let child = parse_name(child)?;
            let action = Action::SubnameRemove { child };
            (common, place(common, Bound::Version)?, action)
        }
        OpCommand::SubnameRelease { common, child } => {
            let child = parse_name(child)?;
            let action = Action::SubnameRelease { child };
            (common, place(common, Bound::Version)?, action)
        }
    };
    build(common, place, action, json, out)
}

// ----- state and codes --------------------------------------------------

fn state_show(
    file: &Path,
    name: Option<&str>,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let snapshot = Snapshot::read(&read_text(file)?)?;
    let ledger = snapshot.state.ledger();
    let Some(text) = name else {
        return print_names(&snapshot, json, out);
    };
    let name = parse_name(text)?;
    let record = snapshot
        .state
        .record(&name)
        .ok_or_else(|| NamesError::new(NamesCode::NameUnknown, format!("{name} is not there")))?;
    let below = snapshot.state.below(&name);
    if json {
        let report = RecordReport {
            schema_version: SCHEMA_VERSION,
            kind: "name",
            ledger,
            height: snapshot.height,
            at: snapshot.at,
            record,
            below: below_report(&below),
        };
        return print_json(&report, out);
    }
    let mut lines = vec![
        format!("Name: {} ({})", record.name, record.mode),
        format!("Owner: {}", record.owner.describe()),
        format!("Epoch: {}", record.epoch),
        format!("Version: {}", record.version),
        format!("Shows: {}", target_text(record.target.as_ref())),
    ];
    let now = now_ms()?.max(snapshot.at);
    match (record.expires_at, snapshot.state.life(&name, now)) {
        (None, _) => lines.push("It lives as long as the name above".to_owned()),
        (Some(end), Some(Life::Active)) => lines.push(format!("Registered until: {end}")),
        (Some(end), _) => lines.push(format!(
            "EXPIRED at {end}. It shows nothing until its owner renews it"
        )),
    }
    for admin in &record.admins {
        let words: Vec<&str> = admin.permissions.iter().map(|one| one.as_str()).collect();
        lines.push(format!(
            "Administrator: {} may change {} until {} (appointment {})",
            admin.key.describe(),
            words.join(", "),
            admin.until,
            admin.appointed_by
        ));
    }
    if let Some(manager) = &record.manager {
        lines.push(format!("Manager: {}", manager.describe()));
    }
    if let Some(recovery) = &record.recovery {
        lines.push(format!(
            "Recovery: {} after {} milliseconds",
            recovery.by.describe(),
            recovery.delay_ms
        ));
        if !recovery.owner_can_cancel {
            lines.push("The owner alone cannot cancel a recovery".to_owned());
        }
        if recovery.guard_ms > 0 {
            lines.push(format!("Guard: {} milliseconds", recovery.guard_ms));
        }
    }
    if let Some(transfer) = &record.pending_transfer {
        lines.push(format!(
            "OFFERED TO: {}, until {} (transfer {})",
            transfer.to.describe(),
            transfer.expires_at,
            transfer.id
        ));
    }
    if let Some(recovery) = &record.pending_recovery {
        lines.push(format!(
            "BEING RECOVERED FOR: {}, ready at {} (recovery {})",
            recovery.new_owner.describe(),
            recovery.ready_at,
            recovery.id
        ));
    }
    if let Some(guarded) = &record.pending_guarded {
        lines.push(format!(
            "WAITS TO {}, from {} on (change {})",
            guarded.change.describe(),
            guarded.ready_at,
            guarded.id
        ));
    }
    lines.extend(below_lines(&below));
    print_lines(&lines, out)
}

fn name_line(record: &NameRecord) -> NameLine<'_> {
    NameLine {
        id: record.id,
        name: &record.name,
        owner: &record.owner,
        epoch: record.epoch,
        version: record.version,
        target: record.target,
    }
}

fn below_report<'a>(below: &Below<'a>) -> BelowReport<'a> {
    let lines = |records: &[&'a NameRecord]| -> Vec<NameLine<'a>> {
        records.iter().map(|&one| name_line(one)).collect()
    };
    BelowReport {
        included: lines(&below.included),
        not_included: lines(&below.not_included),
    }
}

/// The names below a name, in words.
fn below_lines(below: &Below<'_>) -> Vec<String> {
    let mut lines = vec![format!(
        "Names below it that go along on a transfer: {}",
        below.included.len()
    )];
    for record in &below.included {
        lines.push(format!(
            "  {}, showing {}",
            record.name,
            target_text(record.target.as_ref())
        ));
    }
    lines.push(format!(
        "NAMES BELOW IT THAT BELONG TO OTHERS AND DO NOT GO ALONG: {}",
        below.not_included.len()
    ));
    for record in &below.not_included {
        lines.push(format!(
            "  {}, owned by {}",
            record.name,
            record.owner.describe()
        ));
    }
    lines
}

fn print_names(snapshot: &ReadSnapshot, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let ledger = snapshot.state.ledger();
    if json {
        let names = snapshot.state.records().map(name_line).collect();
        let report = NamesReport {
            schema_version: SCHEMA_VERSION,
            kind: "names",
            ledger,
            height: snapshot.height,
            at: snapshot.at,
            names,
        };
        return print_json(&report, out);
    }
    let mut lines = vec![
        format!("Ledger: {ledger}"),
        format!("Height: {}, time {}", snapshot.height, snapshot.at),
    ];
    let mut names: Vec<String> = snapshot
        .state
        .records()
        .map(|record| format!("{}  {}", record.name, record.owner.describe()))
        .collect();
    names.sort_unstable();
    lines.append(&mut names);
    print_lines(&lines, out)
}

fn state_history(file: &Path, name: &str, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let snapshot = Snapshot::read(&read_text(file)?)?;
    let name = parse_name(name)?;
    let history = snapshot
        .state
        .history(&name)
        .ok_or_else(|| NamesError::new(NamesCode::NameUnknown, format!("{name} is not there")))?;
    if json {
        let report = HistoryReport {
            schema_version: SCHEMA_VERSION,
            kind: "history",
            ledger: snapshot.state.ledger(),
            name: &name,
            history,
        };
        return print_json(&report, out);
    }
    let mut lines = vec![format!("History of {name}")];
    for entry in history {
        lines.push(format!(
            "time {}, height {}, epoch {}, version {}: {}",
            entry.at,
            entry.height,
            entry.epoch,
            entry.version,
            entry.change.describe()
        ));
        let signers: Vec<String> = entry.signers.iter().map(OwnerKey::to_string).collect();
        lines.push(format!(
            "  operation {}, signed by {}",
            entry.operation,
            signers.join(", ")
        ));
    }
    print_lines(&lines, out)
}

fn codes(json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let codes = registry();
    if json {
        let report = CodeReport {
            schema_version: SCHEMA_VERSION,
            kind: "codes",
            codes,
        };
        return print_json(&report, out);
    }
    let lines: Vec<String> = codes
        .iter()
        .map(|entry| format!("{}  {}  {}", entry.code, entry.severity, entry.title))
        .collect();
    print_lines(&lines, out)
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;
    use crate::testing::owner;

    #[test]
    fn the_command_line_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn several_keys_need_a_threshold() {
        let keys: Vec<String> = (1..=3)
            .map(|number| owner(number).key().to_string())
            .collect();
        assert!(matches!(parse_owner(&keys, None), Err(Failure::Usage(_))));
        let owner = parse_owner(&keys, Some(2)).expect("2 of 3");
        assert_eq!((owner.keys().len(), owner.threshold()), (3, 2));
        let owner = parse_owner(&keys[..1], None).expect("one key");
        assert_eq!(owner.threshold(), 1);
        assert!(matches!(
            parse_owner(&["x".to_owned()], None),
            Err(Failure::Coded(_))
        ));
    }

    #[test]
    fn a_typed_name_becomes_lower_case() {
        let name = parse_name("MyCompany.AI").expect("a name");
        assert_eq!(name.as_str(), "mycompany.ai");
        assert!(parse_name("É.ai").is_err());
    }
}
