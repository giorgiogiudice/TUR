// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The commands under `names`.
//!
//! Each of them asks the daemon and ends with a line that says how fresh the
//! answer is, but for `names witness-init`, which needs no daemon. Making and
//! signing operations is not here: that is the program `tur-names`, which needs
//! no daemon and should have the key where the person wants it.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use clap::{Args, Subcommand};
use serde::{Deserialize, Serialize};
use tur_names::op::Target;
use tur_names::record::Life;
use tur_names::snapshot::Snapshot;
use tur_names::{NamesCode, NamesError};
use tur_network::files::{read_optional, write_atomic};

use crate::cli::{OutputArgs, POLL, pin_text, read, show, state_directory};
use crate::client::Client;
use crate::config::{effective_uid, refuse_root};
use crate::control::{self, Call, Nothing};
use crate::control_names::{
    AddContact, AskHistory, AskOffers, AskOperation, AskState, Below, ContactList, Decision,
    Freshness, NameHistory, NameOnly, NamesStatus, Offer, Offers, Party, RemoveContact, Resolved,
    SavedState, Shown, Submission, SubmitName, TrackedList, WitnessRole, silence, states,
};
use crate::errors::{Failure, ShellCode};
use crate::log::utc;
use crate::names::store::NAMES_DIRECTORY;
use crate::names::{WitnessMade, init_witness};

/// How many seconds `names wait` waits unless told otherwise.
const DEFAULT_TIMEOUT: u64 = 60;

/// The commands under `names`.
#[derive(Debug, Subcommand)]
pub enum NamesCommand {
    /// Show how far this computer is with the ledger, and its witnesses
    Status(OutputArgs),
    /// Show which site a name shows
    Resolve(NameArgs),
    /// Show who owns a name, what is about to happen to it, and what a transfer
    /// includes
    Show(NameArgs),
    /// Show everything that happened to a name
    History(HistoryArgs),
    /// Hand in an operation that "tur-names op" has signed
    Submit(SubmitArgs),
    /// Wait until an operation is recorded or refused
    Wait(WaitArgs),
    /// List the operations that are not decided yet
    Tracked(OutputArgs),
    /// List the names that are offered to somebody
    Offers(OffersArgs),
    /// The verified state of the ledger, for making operations with "tur-names"
    State {
        /// What to do
        #[command(subcommand)]
        command: NamesStateCommand,
    },
    /// The addresses of witnesses
    Contact {
        /// What to do
        #[command(subcommand)]
        command: ContactCommand,
    },
    /// Make a node ready to be a witness that HAS NEVER VOTED on this ledger
    ///
    /// Run it once on each witness of a new ledger, before its first start with
    /// "run --names-witness". The daemon must not run. The witness then votes at
    /// once.
    ///
    /// By running it you say: this node has never voted on this ledger. Nothing
    /// here can check that. If it is not true, for example because the state
    /// directory was lost, the witness can vote twice in the same epoch and help
    /// to make two histories final. Other witnesses that see two such votes keep
    /// them as a proof, with the signatures of this node.
    ///
    /// If you are not sure, do not run it. Without it a witness is silent at
    /// first: it votes after 66 epochs, and when enough other witnesses have said
    /// how far they are.
    ///
    /// It is refused if a witness of this ledger has left anything here.
    WitnessInit(WitnessInitArgs),
}

/// Options of `names witness-init`.
#[derive(Debug, Args)]
pub struct WitnessInitArgs {
    /// The genesis document of the ledger. This node has to be a witness in it
    #[arg(long, value_name = "GENESIS_FILE")]
    pub names_ledger: PathBuf,
    /// The state directory [default: $XDG_STATE_HOME/tur-network]
    #[arg(long, value_name = "DIR")]
    pub state_dir: Option<PathBuf>,
    /// Run even as root. For tests in network namespaces
    #[arg(long)]
    pub allow_root: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// The commands under `names state`.
#[derive(Debug, Subcommand)]
pub enum NamesStateCommand {
    /// Write it to a file for "tur-names op ... --state FILE"
    Export(StateExportArgs),
}

/// Options of `names state export`.
#[derive(Debug, Args)]
pub struct StateExportArgs {
    /// The file. One that is a saved state already is replaced, and any other
    /// is left alone
    pub file: PathBuf,
    /// Also if the witnesses do not confirm at the moment what is known here
    #[arg(long)]
    pub even_if_stale: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// What `names state export` has done.
#[derive(Debug, Serialize, Deserialize)]
struct Exported {
    file: String,
    names: u64,
    freshness: Freshness,
}

/// The commands under `names contact`.
#[derive(Debug, Subcommand)]
pub enum ContactCommand {
    /// Add the address of a witness, or replace the one there is
    Add(ContactAddArgs),
    /// Forget the address of a witness
    Remove(ContactRemoveArgs),
    /// List the addresses
    List(OutputArgs),
}

/// Options of the commands that are about one name.
#[derive(Debug, Args)]
pub struct NameArgs {
    /// The name, such as mycompany.tur.alt
    pub name: String,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `names history`.
#[derive(Debug, Args)]
pub struct HistoryArgs {
    /// The name
    pub name: String,
    /// How many of the oldest steps to leave out
    #[arg(long, value_name = "N", default_value_t = 0)]
    pub skip: u64,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `names submit`.
#[derive(Debug, Args)]
pub struct SubmitArgs {
    /// The file that "tur-names op" has written, or - for the standard input
    pub file: PathBuf,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `names wait`.
#[derive(Debug, Args)]
pub struct WaitArgs {
    /// The identifier of the operation, as "names submit" printed it
    pub operation: String,
    /// How many seconds to wait at most
    #[arg(long, value_name = "SECONDS", default_value_t = DEFAULT_TIMEOUT)]
    pub timeout: u64,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `names offers`.
#[derive(Debug, Args)]
pub struct OffersArgs {
    /// The public key of the person
    pub key: String,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `names contact add`.
#[derive(Debug, Args)]
pub struct ContactAddArgs {
    /// NODE@ADDRESS, such as <node identifier>@192.0.2.7:4433. Several addresses
    /// are separated by commas
    pub contact: String,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `names contact remove`.
#[derive(Debug, Args)]
pub struct ContactRemoveArgs {
    /// The identifier of the witness
    pub node: String,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Asks the daemon and prints the answer.
pub(crate) fn ask(
    command: NamesCommand,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    match command {
        NamesCommand::Status(output) => {
            let value = client.call(&Call::NamesStatus(Nothing {}))?;
            show(out, output, value, |status: NamesStatus| {
                status_text(&status)
            })
        }
        NamesCommand::Resolve(arguments) => {
            let name = arguments.name;
            let value = client.call(&Call::NamesResolve(NameOnly { name }))?;
            show(out, arguments.output, value, |found: Resolved| {
                resolved_text(&found)
            })
        }
        NamesCommand::Show(arguments) => {
            let name = arguments.name;
            let value = client.call(&Call::NamesShow(NameOnly { name }))?;
            show(out, arguments.output, value, |shown: Shown| {
                shown_text(&shown)
            })
        }
        NamesCommand::History(arguments) => {
            let value = client.call(&Call::NamesHistory(AskHistory {
                name: arguments.name,
                skip: arguments.skip,
                limit: None,
            }))?;
            let skipped = arguments.skip;
            show(out, arguments.output, value, |history: NameHistory| {
                history_text(&history, skipped)
            })
        }
        NamesCommand::Submit(arguments) => {
            let operation = read_operation(&arguments.file)?;
            let value = client.call(&Call::NamesSubmit(SubmitName { operation }))?;
            let decision = read::<Decision>(value.clone())?;
            show(out, arguments.output, value, |decision: Decision| {
                decision_text(&decision)
            })?;
            refusal(decision.submission)
        }
        NamesCommand::Wait(arguments) => wait(&arguments, client, out),
        NamesCommand::Tracked(output) => {
            let value = client.call(&Call::NamesTracked(Nothing {}))?;
            show(out, output, value, |tracked: TrackedList| {
                tracked_text(&tracked)
            })
        }
        NamesCommand::Offers(arguments) => {
            let key = arguments.key;
            let value = client.call(&Call::NamesOffers(AskOffers { key }))?;
            show(out, arguments.output, value, |offers: Offers| {
                offers_text(&offers)
            })
        }
        NamesCommand::State {
            command: NamesStateCommand::Export(arguments),
        } => export(&arguments, client, out),
        NamesCommand::Contact { command } => {
            let (call, output) = match command {
                ContactCommand::Add(arguments) => {
                    let contact = arguments.contact;
                    let call = Call::NamesContactAdd(AddContact { contact });
                    (call, arguments.output)
                }
                ContactCommand::Remove(arguments) => {
                    let node = arguments.node;
                    let call = Call::NamesContactRemove(RemoveContact { node });
                    (call, arguments.output)
                }
                ContactCommand::List(output) => (Call::NamesContacts(Nothing {}), output),
            };
            let value = client.call(&call)?;
            show(out, output, value, |list: ContactList| contacts_text(&list))
        }
        // Handled before there is a client.
        NamesCommand::WitnessInit(_) => Ok(()),
    }
}

/// Makes a node ready to be a witness that has never voted. Needs no daemon.
pub(crate) fn witness_init(
    arguments: WitnessInitArgs,
    out: &mut impl Write,
) -> Result<(), Failure> {
    // As the daemon, which could not read what root has written.
    refuse_root(effective_uid()?, arguments.allow_root)?;
    let state_dir = state_directory(arguments.state_dir)?;
    let made = init_witness(&state_dir, &arguments.names_ledger)?;
    let value = control::to_value(&made)?;
    show(out, arguments.output, value, |made: WitnessMade| {
        format!(
            "Node {}\nis ready to be a witness of the ledger {}.\nYou have said that it has never \
             voted on this ledger. If that is not so, delete the directory \"witness\" of the \
             ledger in {} before the daemon is started.\n",
            made.node,
            made.ledger,
            made.state_dir.join(NAMES_DIRECTORY).display()
        )
    })
}

/// Writes the state the daemon has verified to a file.
///
/// This program writes it and not the daemon: the file belongs to the person
/// who asks, its path counts from where they are, and the daemon can run with
/// other rights than theirs or without access to their files.
fn export(
    arguments: &StateExportArgs,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let refused = |detail: &str| {
        let detail = format!("{}: {detail}", arguments.file.display());
        NamesError::new(NamesCode::FileUnwritable, detail)
    };
    let path = std::path::absolute(&arguments.file).map_err(|error| refused(&error.to_string()))?;
    // It could be the key of a person.
    if read_optional(&path)?.is_some_and(|text| Snapshot::read(&text).is_err()) {
        return Err(refused("there is a file that is not a saved state").into());
    }
    let value = client.call(&Call::NamesState(AskState {
        even_if_stale: arguments.even_if_stale,
    }))?;
    let saved = read::<SavedState>(value)?;
    // As the program that will use it does.
    let checked = Snapshot::read(&saved.state)?;
    write_atomic(&path, &saved.state)?;
    let exported = Exported {
        file: path.display().to_string(),
        names: checked.state.records().count() as u64,
        freshness: saved.freshness,
    };
    let value = control::to_value(&exported)?;
    show(out, arguments.output, value, |exported: Exported| {
        format!(
            "{} names in {}\n{}",
            exported.names,
            exported.file,
            fresh_text(&exported.freshness)
        )
    })
}

/// The text of a file or of the standard input, up to what the daemon takes.
fn read_operation(file: &Path) -> Result<String, Failure> {
    let failed = |error: std::io::Error| {
        Failure::new(
            ShellCode::RequestInvalid,
            format!("{}: {error}", file.display()),
        )
    };
    let mut text = String::new();
    let limit = control::MAX_LINE as u64;
    if file.as_os_str() == "-" {
        let mut input = std::io::stdin().lock().take(limit);
        input.read_to_string(&mut text).map_err(failed)?;
    } else {
        let mut input = std::fs::File::open(file).map_err(failed)?.take(limit);
        input.read_to_string(&mut text).map_err(failed)?;
    }
    Ok(text)
}

/// Asks again and again until the operation is decided. The daemon answers each
/// time at once, so this ends when it should also if the operation can stay
/// open for days.
fn wait(arguments: &WaitArgs, client: &mut Client, out: &mut impl Write) -> Result<(), Failure> {
    let call = Call::NamesWait(AskOperation {
        operation: arguments.operation.clone(),
    });
    let start = Instant::now();
    let patience = Duration::from_secs(arguments.timeout);
    loop {
        let value = client.call(&call)?;
        let decision = read::<Decision>(value.clone())?;
        let is_open = is_open(&decision.submission);
        let left = patience.saturating_sub(start.elapsed());
        if is_open && !left.is_zero() {
            std::thread::sleep(POLL.min(left));
            continue;
        }
        show(out, arguments.output, value, |decision: Decision| {
            decision_text(&decision)
        })?;
        if is_open {
            return Err(ShellCode::NamesUndecided.into());
        }
        return refusal(decision.submission);
    }
}

fn is_open(submission: &Submission) -> bool {
    submission.state == states::HELD || submission.state == states::PENDING
}

/// The reason why an operation was refused, as the end of the command.
fn refusal(submission: Submission) -> Result<(), Failure> {
    match (submission.code, submission.message) {
        (Some(code), Some(message)) => Err(Failure {
            code: code.as_str().to_owned(),
            message,
        }),
        _ => Ok(()),
    }
}

// ----- What people read -------------------------------------------------

fn fresh_text(fresh: &Freshness) -> String {
    let since = match fresh.verified_as_of {
        Some(time) => format!("confirmed by enough witnesses as of {}", utc(time)),
        None => "NOT CONFIRMED by enough witnesses since the daemon was started".to_owned(),
    };
    let standing = match fresh.standing.as_str() {
        "current" => String::new(),
        "behind" => format!("; BEHIND by {} blocks or more", fresh.missing_blocks),
        _ if fresh.verified_as_of.is_some() => "; NOT CONFIRMED SINCE".to_owned(),
        _ => String::new(),
    };
    format!("Block {}, {since}{standing}.\n", fresh.height)
}

fn life_text(life: Option<Life>) -> &'static str {
    match life {
        Some(Life::Active) => "registered",
        Some(Life::Grace) => "EXPIRED; only its owner can renew it",
        Some(Life::Free) => "EXPIRED; anybody can register it",
        None => "not registered",
    }
}

fn target_text(target: Option<&Target>) -> String {
    match target {
        None => "no site".to_owned(),
        Some(target) => match target.pin {
            None => format!("{} (its newest version)", target.site),
            Some(pin) => format!("{}, only version {}", target.site, pin.seq),
        },
    }
}

fn party_text(party: &Party) -> String {
    let mut text = String::new();
    if party.keys.len() > 1 {
        let _ = writeln!(
            text,
            "    {} of these {} keys together:",
            party.threshold,
            party.keys.len()
        );
    }
    for key in &party.keys {
        let _ = writeln!(
            text,
            "    {}\n      fingerprint {}, aloud: {}",
            key.key, key.fingerprint, key.spoken
        );
    }
    text
}

fn below_text(below: &Below) -> String {
    let list = |title: &str, names: &[tur_names::Name], count: u64| {
        if count == 0 {
            return String::new();
        }
        let mut text = format!("  {title} ({count}):\n");
        for name in names {
            let _ = writeln!(text, "    {name}");
        }
        if (names.len() as u64) < count {
            text += "    and more\n";
        }
        text
    };
    list(
        "Names below it that a transfer includes",
        &below.included,
        below.included_count,
    ) + &list(
        "Names below it that a transfer does NOT include",
        &below.not_included,
        below.not_included_count,
    )
}

fn offer_text(offer: &Offer) -> String {
    let mut text = format!(
        "Offer of {}\n  offer {}, for epoch {}, valid until {}\n  from:\n{}  to:\n{}",
        offer.name,
        offer.transfer,
        offer.epoch,
        utc(offer.expires_at),
        party_text(&offer.from),
        party_text(&offer.to),
    );
    let keep = if offer.keep_target {
        "the recipient may keep it"
    } else {
        "the recipient has to choose another"
    };
    let _ = writeln!(
        text,
        "  It shows {}; {keep}.",
        target_text(offer.target.as_ref())
    );
    if let Some(hash) = &offer.note_hash {
        let _ = writeln!(text, "  There is an agreement with the hash {hash}.");
    }
    text += &below_text(&offer.below);
    text += "  A transfer includes the name. It does not include the site, its key or its files. \
             The administrators and the recovery of the old owner end with it.\n";
    text
}

/// Whether the witness here votes, and if not, why.
fn voting_text(role: &WitnessRole, status: &NamesStatus) -> String {
    if let Some(code) = &role.code {
        return format!("THE WITNESS HERE DOES NOT VOTE: {code}\n");
    }
    let Some(last) = role.silent_until else {
        return format!(
            "The witness here votes. {} operations wait, {} others are connected.\n",
            role.waiting, role.guests
        );
    };
    let others = (status.witnesses.len() as u64).saturating_sub(1);
    let enough = status.quorum.min(others);
    let mut text = "THE WITNESS HERE IS SILENT and does not vote yet: it was started without a \
                    record of its votes.\n"
        .to_owned();
    if role.silent_for.as_deref() == Some(silence::WINDOW) {
        let epochs = last.saturating_add(1).saturating_sub(status.epoch);
        let seconds = epochs.saturating_mul(status.epoch_ms).div_ceil(1_000);
        let _ = writeln!(
            text,
            "  It waits until epoch {last} is over, in about {seconds} seconds. After that \
             {enough} other witnesses have to say how far they are."
        );
    } else {
        let _ = writeln!(
            text,
            "  Epoch {last} is over. It waits until {enough} other witnesses have said how far \
             they are, and until it has all that they have."
        );
    }
    text
}

fn status_text(status: &NamesStatus) -> String {
    let mut text = format!(
        "Ledger {}\n  {}\nThis computer is a {}.\n",
        status.ledger,
        crate::cli::plain(&status.note),
        status.role
    );
    text += &fresh_text(&status.freshness);
    if status.halted {
        text += "HALTED: two final blocks contradict each other. Nothing about names can be \
                 relied on until somebody has looked at it.\n";
    }
    if !status.saved {
        text += "NOT SAVED: the disk did not take everything. The daemon keeps trying.\n";
    }
    let _ = writeln!(
        text,
        "Witnesses ({} of {} have to agree):",
        status.quorum,
        status.witnesses.len()
    );
    for witness in &status.witnesses {
        let link = if witness.this {
            "this computer"
        } else if witness.connected {
            "connected"
        } else if witness.contact.is_some() {
            "not connected"
        } else {
            "no address known"
        };
        let head = match &witness.last_head {
            Some(head) => format!("at block {} on {}", head.final_height, utc(head.at)),
            None => "has said nothing yet".to_owned(),
        };
        let _ = writeln!(text, "  {} {link}, {head}", witness.fingerprint);
    }
    if let Some(role) = &status.witness {
        text += &voting_text(role, status);
        if role.evidence > 0 {
            let _ = writeln!(
                text,
                "Witnesses contradicted themselves {} times; the log says which.",
                role.evidence
            );
        }
        if let Some(newest) = &role.newest_evidence {
            let _ = writeln!(
                text,
                "{} proofs that a witness contradicted itself are kept. The newest: {newest}",
                role.evidence_files
            );
        }
    }
    if status.tracked > 0 {
        let _ = writeln!(
            text,
            "{} operations are not decided: see \"names tracked\".",
            status.tracked
        );
    }
    text
}

fn resolved_text(found: &Resolved) -> String {
    let shown = match found.life {
        Some(Life::Active) => format!("shows {}", target_text(found.target.as_ref())),
        life => format!("is {}", life_text(life)),
    };
    format!("{} {shown}\n{}", found.name, fresh_text(&found.freshness))
}

fn shown_text(shown: &Shown) -> String {
    let mut text = format!("{}: {}\n", shown.name, life_text(shown.life));
    if let Some(owner) = &shown.owner {
        let _ = write!(text, "  owner:\n{}", party_text(owner));
    }
    if let Some(record) = &shown.record {
        let _ = writeln!(text, "  shows: {}", target_text(record.target.as_ref()));
        if let Some(site) = &shown.site_here {
            let _ = writeln!(
                text,
                "  that site here: version {}, pin: {}",
                site.version,
                pin_text(site.version, &site.record)
            );
        }
        if let Some(expires_at) = record.expires_at {
            let _ = writeln!(text, "  registered until {}", utc(expires_at));
        }
        for admin in &record.admins {
            let _ = writeln!(
                text,
                "  administrator {} until {}",
                admin.key.describe(),
                utc(admin.until)
            );
        }
        if let Some(recovery) = &record.pending_recovery {
            let _ = writeln!(
                text,
                "  A RECOVERY WAITS: from {} the name can go to {}",
                utc(recovery.ready_at),
                recovery.new_owner.describe()
            );
        }
        if record.pending_guarded.is_some() {
            text += "  A guarded change waits; --json shows it.\n";
        }
    }
    if let Some(next) = &shown.next {
        let _ = writeln!(
            text,
            "  the next operation is made for epoch {}, version {}",
            next.epoch, next.version
        );
    }
    match &shown.offer {
        // It has the names below in it.
        Some(offer) => text += &offer_text(offer),
        None => text += &below_text(&shown.below),
    }
    text + &fresh_text(&shown.freshness)
}

fn history_text(history: &NameHistory, skipped: u64) -> String {
    let mut text = format!("{}: {} steps\n", history.name, history.count);
    for entry in &history.entries {
        let signers: Vec<String> = entry.signers.iter().map(|key| key.fingerprint()).collect();
        let _ = writeln!(
            text,
            "{} block {}, epoch {}, version {}\n  {}\n  signed by {}, operation {}",
            utc(entry.at),
            entry.height,
            entry.epoch,
            entry.version,
            entry.change.describe(),
            signers.join(", "),
            entry.operation
        );
    }
    let told = skipped.saturating_add(history.entries.len() as u64);
    if told < history.count {
        let _ = writeln!(text, "There are more: use --skip {told}.");
    }
    text + &fresh_text(&history.freshness)
}

fn submission_text(submission: &Submission) -> String {
    let state = match submission.state.as_str() {
        states::HELD => "waits here until its announcement is old enough".to_owned(),
        states::PENDING => match submission.witness_said {
            Some(code) => format!("not decided; a witness said {code}"),
            None => "not decided".to_owned(),
        },
        states::FINAL => match submission.height {
            Some(height) => format!("recorded in block {height}"),
            None => "recorded".to_owned(),
        },
        _ => match submission.code {
            Some(code) => format!("REFUSED, {code}"),
            None => "REFUSED".to_owned(),
        },
    };
    let saved = if submission.saved {
        ""
    } else {
        " (NOT SAVED: hand it in again if the daemon is restarted)"
    };
    format!("{}\n  {state}{saved}\n", submission.operation)
}

fn decision_text(decision: &Decision) -> String {
    submission_text(&decision.submission) + &fresh_text(&decision.freshness)
}

fn tracked_text(tracked: &TrackedList) -> String {
    let mut text: String = tracked.operations.iter().map(submission_text).collect();
    if tracked.operations.is_empty() {
        text += "Everything that was handed in here is decided.\n";
    }
    text + &fresh_text(&tracked.freshness)
}

fn offers_text(offers: &Offers) -> String {
    let mut text: String = offers.offers.iter().map(offer_text).collect();
    if offers.offers.is_empty() {
        text += "No name is offered to this key.\n";
    }
    text + &fresh_text(&offers.freshness)
}

fn contacts_text(list: &ContactList) -> String {
    if list.contacts.is_empty() {
        return "No address of a witness is known.\n".to_owned();
    }
    let mut text = list.contacts.join("\n");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control_names::WitnessState;

    fn fresh(standing: &str, verified_as_of: Option<u64>) -> Freshness {
        Freshness {
            height: 7,
            at: 0,
            verified_as_of,
            standing: standing.to_owned(),
            code: None,
            missing_blocks: 3,
        }
    }

    #[test]
    fn a_reader_sees_how_fresh_an_answer_is() {
        let text = fresh_text(&fresh("current", Some(0)));
        assert_eq!(
            text,
            "Block 7, confirmed by enough witnesses as of 1970-01-01 00:00:00 UTC.\n"
        );
        assert!(fresh_text(&fresh("behind", Some(0))).contains("BEHIND by 3"));
        assert!(fresh_text(&fresh("unconfirmed", Some(0))).contains("NOT CONFIRMED SINCE"));
        assert!(fresh_text(&fresh("unconfirmed", None)).contains("NOT CONFIRMED by"));
    }

    #[test]
    fn a_silent_witness_says_what_it_waits_for() {
        let mut role = WitnessRole {
            running: true,
            code: None,
            last_epoch: 165,
            silent_until: Some(165),
            silent_for: Some(silence::WINDOW.to_owned()),
            waiting: 0,
            guests: 2,
            evidence: 0,
            evidence_files: 0,
            newest_evidence: None,
        };
        let witness = WitnessState {
            node: tur_network::NodeSecret::from_seed([1; 32]).node_id(),
            fingerprint: String::new(),
            this: false,
            contact: None,
            connected: false,
            last_head: None,
        };
        let mut status = NamesStatus {
            ledger: "0".repeat(64).parse().expect("an identifier"),
            note: String::new(),
            role: "witness".to_owned(),
            epoch_ms: 2_000,
            epoch: 100,
            quorum: 3,
            freshness: fresh("unconfirmed", None),
            halted: false,
            saved: true,
            witnesses: vec![witness; 4],
            tracked: 0,
            witness: Some(role.clone()),
        };
        let text = status_text(&status);
        assert!(text.contains("SILENT"), "{text}");
        assert!(text.contains("epoch 165 is over, in about 132 seconds"));
        assert!(text.contains("3 other witnesses have to say"));

        role.silent_for = Some(silence::STATEMENTS.to_owned());
        status.epoch = 170;
        let text = voting_text(&role, &status);
        assert!(text.contains("Epoch 165 is over. It waits until 3 other"));
        role.silent_until = None;
        assert!(voting_text(&role, &status).starts_with("The witness here votes. 0 "));
        role.code = Some("X".to_owned());
        assert_eq!(
            voting_text(&role, &status),
            "THE WITNESS HERE DOES NOT VOTE: X\n"
        );
    }

    #[test]
    fn a_refused_operation_ends_with_its_code() {
        let mut submission = Submission {
            operation: "0".repeat(64).parse().expect("an identifier"),
            state: states::REFUSED.to_owned(),
            height: None,
            code: Some(NamesCode::NotAuthorised),
            message: Some("why".to_owned()),
            witness_said: None,
            saved: true,
        };
        assert!(!is_open(&submission));
        let failure = refusal(submission.clone()).expect_err("refused");
        assert_eq!(failure.code, NamesCode::NotAuthorised.as_str());
        submission.state = states::PENDING.to_owned();
        assert!(is_open(&submission));
        submission.code = None;
        assert_eq!(refusal(submission), Ok(()));
    }
}
