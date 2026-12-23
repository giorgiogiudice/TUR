// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Tests that run the built `tur-names` binary on files in a directory of
//! their own. Nothing here uses a network; the saved states come from the
//! simulation.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use support::{DAY_MS, Network, node, owner, shows, single, site};
use tur_names::op::SubnameMode;
use tur_names::owner::write_new_owner_key;
use tur_names::{Genesis, NamesError, OwnerSpec, SignedOperation, State, Target};
use tur_network::ContentId;

const BINARY: &str = env!("CARGO_BIN_EXE_tur-names");

/// A scratch directory removed on drop.
struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Scratch {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let process = std::process::id();
        let path = std::env::temp_dir().join(format!("tur-names-cli-{process}-{unique}-{label}"));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("the scratch directory is created");
        Scratch { path }
    }

    /// Runs the program in this directory, so that file names are short.
    fn run(&self, args: &[&str]) -> Run {
        let output = Command::new(BINARY)
            .args(args)
            .current_dir(&self.path)
            .env_clear()
            .output()
            .expect("the tur-names binary starts");
        Run {
            status: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8(output.stdout).expect("stdout is UTF-8"),
            stderr: String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        }
    }

    /// Runs a command that must succeed and returns its standard output.
    fn ok(&self, args: &[&str]) -> String {
        let result = self.run(args);
        assert_eq!(result.status, 0, "{args:?}\n{}", result.stderr);
        assert!(result.stderr.is_empty(), "{args:?}\n{}", result.stderr);
        result.stdout
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut all: Vec<&str> = args.to_vec();
        all.push("--json");
        serde_json::from_str(&self.ok(&all)).unwrap_or_else(|error| panic!("{args:?}: {error}"))
    }

    /// Runs a command that must stop with this code.
    fn refused(&self, args: &[&str], code: &str) {
        let result = self.run(args);
        assert_eq!(result.status, 1, "{args:?}\n{}", result.stderr);
        assert!(result.stdout.is_empty(), "{args:?}\n{}", result.stdout);
        assert!(result.stderr.starts_with(code), "{}", result.stderr);
    }

    fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.file(name)).expect("it can be read")
    }

    /// The key file of an owner of the simulation.
    fn key(&self, number: u8) -> String {
        let name = format!("key-{number}.json");
        write_new_owner_key(&self.file(&name), [number; 32]).expect("a new key file");
        name
    }

    fn operation(&self, name: &str) -> SignedOperation {
        serde_json::from_str(&self.read(name)).expect("an operation")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct Run {
    status: i32,
    stdout: String,
    stderr: String,
}

fn mode(path: &Path) -> u32 {
    let metadata = std::fs::metadata(path).expect("it exists");
    metadata.permissions().mode() & 0o777
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().expect("a text")
}

/// The text form of the key of an owner of the simulation.
fn key_text(number: u8) -> String {
    owner(number).key().to_string()
}

/// Writes a genesis document with one witness and the suffix `tur.alt`.
fn new_genesis(scratch: &Scratch) {
    let witness = node(1).to_string();
    scratch.ok(&[
        "genesis",
        "new",
        "--witness",
        &witness,
        "--suffix",
        "tur.alt",
        "--out",
        "genesis.json",
    ]);
}

fn apply(state: &mut State, operation: &SignedOperation, at: u64) -> Result<(), NamesError> {
    let verified = operation.verify().expect("good signatures");
    state.apply(&verified, at, 1).map(|_| ())
}

/// A saved state in which `example.tur` belongs to owner 1, and is offered to
/// two of the owners 21, 22 and 23 if that is wanted.
fn saved_state(scratch: &Scratch, offered: bool) {
    let mut network = Network::new(4, 3);
    let office = network.add_follower(20);
    network.epochs(1);
    network.register(office, "example.tur", 1, shows(1));
    if offered {
        for (child, mode) in [
            ("www.example.tur", SubnameMode::Delegated { manager: None }),
            (
                "shop.example.tur",
                SubnameMode::Independent { owner: single(5) },
            ),
        ] {
            let child = support::name(child);
            let action = tur_names::Action::SubnameCreate { child, mode };
            network.done(office, "example.tur", action, &[&owner(1)]);
        }
        let keys = vec![owner(21).key(), owner(22).key(), owner(23).key()];
        let offer = tur_names::Action::TransferStart {
            to: OwnerSpec::new(keys, 2).expect("2 of 3"),
            keep_target: true,
            expires_at: network.now() + DAY_MS,
            note_hash: None,
        };
        network.done(office, "example.tur", offer, &[&owner(1)]);
    }
    let snapshot = network.follower(office).snapshot();
    let text = snapshot.to_text().expect("written");
    std::fs::write(scratch.file("state.json"), text).expect("written");
}

#[test]
fn a_key_is_created_once_and_shown_in_three_forms() {
    let scratch = Scratch::new("key");
    let created = scratch.json(&["key", "new", "alice.json"]);
    let key = text(&created, "key");
    assert!(key.starts_with('o'), "{key}");
    assert_eq!(key.len(), 65);
    assert_eq!(mode(&scratch.file("alice.json")), 0o600);

    assert_eq!(scratch.json(&["key", "show", "alice.json"]), created);
    let shown = scratch.ok(&["key", "show", "alice.json"]);
    for part in ["key", "fingerprint", "spoken"] {
        assert!(shown.contains(text(&created, part)), "{shown}");
    }
    let before = scratch.read("alice.json");
    scratch.refused(&["key", "new", "alice.json"], "TUR-NAMES-OWNER-011");
    assert_eq!(scratch.read("alice.json"), before);
    scratch.refused(&["key", "show", "bob.json"], "TUR-NAMES-OWNER-010");
}

#[test]
fn a_suffix_of_the_internet_gets_a_warning() {
    let scratch = Scratch::new("genesis");
    let witnesses: Vec<String> = (1..=4).map(|number| node(number).to_string()).collect();
    let mut args = vec!["genesis", "new", "--suffix", "ai", "--out", "risky.json"];
    for witness in &witnesses {
        args.extend(["--witness", witness.as_str()]);
    }
    let shown = scratch.ok(&args);
    assert!(shown.contains("WARNING: names under .ai"), "{shown}");
    assert!(shown.contains("RFC 9476"), "{shown}");

    args[3] = "tur.alt";
    args[5] = "safe.json";
    let shown = scratch.ok(&args);
    assert!(!shown.contains("WARNING"), "{shown}");
    let genesis = Genesis::parse(&scratch.read("safe.json")).expect("a good document");
    let report = scratch.json(&["genesis", "show", "safe.json"]);
    assert_eq!(text(&report, "ledger"), genesis.ledger().to_string());
    assert_eq!(report["quorum"], 3);
    assert_eq!(report["min_commit_age_ms"], 60_000);
    assert_eq!(report["name_lifetime_ms"], 365 * DAY_MS);
    assert_eq!(report["grace_ms"], 30 * DAY_MS);
    assert_eq!(report["warnings"], Value::Array(Vec::new()));
    // A document is never replaced: its bytes are the ledger.
    scratch.refused(&args, "TUR-NAMES-LEDGER-004");
}

#[test]
fn a_name_is_announced_and_registered_with_two_files() {
    let scratch = Scratch::new("register");
    new_genesis(&scratch);
    let key = scratch.key(1);
    let common = [
        "--name",
        "Mine.tur.alt",
        "--key",
        &key,
        "--genesis",
        "genesis.json",
        "--salt-file",
        "salt.txt",
    ];
    let mut announce = vec!["op", "register-commit", "--out", "announce.json"];
    announce.extend(common);
    let shown = scratch.ok(&announce);
    assert!(shown.contains("name: not stated"), "{shown}");
    assert!(!scratch.read("announce.json").contains("mine.tur"));
    assert_eq!(mode(&scratch.file("salt.txt")), 0o600);

    let target = site(1).to_string();
    let pin = format!("7:{}", ContentId::of(b"a record"));
    let mut register = vec!["op", "register", "--out", "register.json"];
    register.extend(["--target", target.as_str(), "--pin", pin.as_str()]);
    register.extend(common);
    let report = scratch.json(&register);
    assert_eq!(text(&report, "word"), "register");
    assert_eq!(text(&report["operation"], "name"), "mine.tur.alt");

    // The ledger takes both, in this order and with a minute between them.
    let genesis = Genesis::parse(&scratch.read("genesis.json")).expect("a good document");
    let mut state = State::new(&genesis);
    let (first, second) = (
        scratch.operation("announce.json"),
        scratch.operation("register.json"),
    );
    // The program took the time of this computer.
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("after 1970");
    let now = since.as_secs() * 1000 + 1000;
    assert!(apply(&mut state, &second, now).is_err());
    apply(&mut state, &first, now).expect("announced");
    assert!(apply(&mut state, &second, now + 59_999).is_err());
    apply(&mut state, &second, now + 60_000).expect("registered");
    let record = state.record(&support::name("mine.tur.alt")).expect("there");
    assert_eq!(record.owner, single(1));
    assert_eq!(
        record.target.and_then(|shown| shown.pin).map(|pin| pin.seq),
        Some(7)
    );

    // The salt of one announcement is not overwritten by another.
    announce[3] = "again.json";
    scratch.refused(&announce, "TUR-NAMES-LEDGER-004");
}

#[test]
fn two_of_three_people_sign_the_same_file() {
    let scratch = Scratch::new("cosign");
    saved_state(&scratch, true);
    let (first, second) = (scratch.key(21), scratch.key(23));
    let shown = scratch.ok(&[
        "op",
        "transfer-accept",
        "--name",
        "example.tur",
        "--state",
        "state.json",
        "--key",
        &first,
        "--out",
        "accept.json",
    ]);
    // Who accepts an unpinned site is told what that means.
    assert!(shown.contains("PREVIOUS OWNER"), "{shown}");
    // And which names come with it and which do not.
    assert!(shown.contains("DO NOT GO ALONG: 1"), "{shown}");
    assert!(shown.contains("shop.example.tur, owned by"), "{shown}");
    let show = ["op", "show", "accept.json", "--state", "state.json"];
    let below = scratch.json(&show)["below"].clone();
    assert_eq!(below["included"][0]["name"], "www.example.tur");
    assert_eq!(below["not_included"][0]["name"], "shop.example.tur");
    let id = scratch.operation("accept.json").id();
    scratch.ok(&["op", "sign", "accept.json", "--key", &second]);
    let both = scratch.operation("accept.json");
    assert_eq!(both.id(), id, "a signature does not change what is signed");

    let shown = scratch.ok(&["op", "show", "accept.json"]);
    for number in [21, 23] {
        let key = owner(number).key();
        assert!(shown.contains(&key.to_string()), "{shown}");
        assert!(shown.contains(&key.fingerprint()), "{shown}");
        assert!(shown.contains(&key.spoken()), "{shown}");
    }
    let again = ["op", "sign", "accept.json", "--key", &second];
    scratch.refused(&again, "TUR-NAMES-OP-001");
    assert_eq!(scratch.operation("accept.json"), both);
    // A file that was changed is not signed.
    let changed = scratch.read("accept.json").replacen("keep", "clear", 1);
    std::fs::write(scratch.file("changed.json"), changed).expect("written");
    let changed = ["op", "show", "changed.json"];
    scratch.refused(&changed, "TUR-NAMES-OP-007");
}

#[test]
fn it_is_shown_who_still_has_to_sign() {
    let scratch = Scratch::new("missing");
    saved_state(&scratch, false);
    let (old, new) = (scratch.key(1), scratch.key(2));
    let to = key_text(2);
    let mut args = vec!["op", "rotate-owner", "--name", "example.tur"];
    args.extend(["--state", "state.json", "--key", &old]);
    args.extend(["--out", "rotate.json", "--to", &to]);
    let shown = scratch.ok(&args);
    assert!(shown.contains("the owner: has signed"), "{shown}");
    assert!(shown.contains("the new keys: ONE MORE"), "{shown}");
    let show = ["op", "show", "rotate.json", "--state", "state.json"];
    let parties = scratch.json(&show)["parties"].clone();
    assert_eq!(parties[0]["missing"], 0);
    assert_eq!(parties[1]["missing"], 1);
    assert_eq!(parties[1]["open"][0], Value::from(to.as_str()));
    scratch.ok(&["op", "sign", "rotate.json", "--key", &new]);
    let parties = scratch.json(&show)["parties"].clone();
    assert_eq!(parties[1]["missing"], 0);
    // Without the state nobody knows whose name it is.
    let shown = scratch.ok(&["op", "show", "rotate.json"]);
    assert!(shown.contains("a saved state tells"), "{shown}");
}

#[test]
fn the_rights_of_recovery_keys_are_said_plainly() {
    let scratch = Scratch::new("guard");
    saved_state(&scratch, false);
    let (key, by) = (scratch.key(1), key_text(9));
    let mut args = vec!["op", "set-recovery", "--name", "example.tur"];
    args.extend(["--state", "state.json", "--key", &key, "--by", &by]);
    args.extend(["--out", "plain.json"]);
    let shown = scratch.ok(&args);
    assert!(shown.contains("no guard"), "{shown}");
    let last = args.len() - 1;
    args[last] = "guarded.json";
    args.extend(["--guard-hours", "48", "--owner-cannot-cancel"]);
    let shown = scratch.ok(&args);
    assert!(shown.contains("CANNOT CANCEL"), "{shown}");
    assert!(shown.contains("wait 172800000 milliseconds"), "{shown}");
    // Nothing waits that could be vetoed.
    let mut args = vec!["op", "guard-veto", "--name", "example.tur"];
    args.extend(["--state", "state.json", "--key", &key]);
    args.extend(["--out", "veto.json"]);
    scratch.refused(&args, "TUR-NAMES-RECOVERY-008");
    args[1] = "guard-finish";
    scratch.refused(&args, "TUR-NAMES-RECOVERY-008");
    // Nor is there a recovery, but one that is named can be cancelled.
    for word in ["recovery-cancel", "recovery-finish"] {
        args[1] = word;
        scratch.refused(&args, "TUR-NAMES-RECOVERY-002");
    }
    let id = "ab".repeat(32);
    args[1] = "recovery-cancel";
    args.extend(["--recovery", &id]);
    let shown = scratch.ok(&args);
    assert!(shown.contains(&id), "{shown}");
    assert!(shown.contains("whatever its version"), "{shown}");
}

#[test]
fn an_administrator_is_dismissed_from_one_appointment() {
    let scratch = Scratch::new("dismiss");
    saved_state(&scratch, false);
    let (key, admin) = (scratch.key(1), key_text(7));
    let mut args = vec!["op", "remove-admin", "--name", "example.tur"];
    args.extend(["--state", "state.json", "--key", &key, "--admin", &admin]);
    args.extend(["--out", "dismissal.json"]);
    scratch.refused(&args, "TUR-NAMES-OWNER-006");
    let id = "cd".repeat(32);
    args.extend(["--appointment", &id]);
    let shown = scratch.ok(&args);
    assert!(shown.contains(&id), "{shown}");
}

#[test]
fn a_transfer_shows_the_recipient_in_every_form() {
    let scratch = Scratch::new("offer");
    saved_state(&scratch, false);
    let key = scratch.key(1);
    let to = key_text(2);
    let mut args = vec!["op", "transfer-start", "--name", "example.tur"];
    args.extend(["--state", "state.json", "--key", &key]);
    args.extend(["--out", "offer.json", "--to", &to]);
    let shown = scratch.ok(&args);
    let recipient = owner(2).key();
    for part in [to.clone(), recipient.fingerprint(), recipient.spoken()] {
        assert!(shown.contains(&part), "{shown}");
    }
    let report = scratch.json(&["op", "show", "offer.json"]);
    assert_eq!(report["operation"]["epoch"], 1);
    assert_eq!(report["operation"]["version"], 1);

    // One wrong letter in a key is noticed.
    let wrong = if to.ends_with('a') { "b" } else { "a" };
    let wrong = format!("{}{wrong}", &to[..to.len() - 1]);
    let last = args.len() - 1;
    args[last] = &wrong;
    scratch.refused(&args, "TUR-NAMES-OWNER-001");
}

#[test]
fn a_saved_state_is_shown_and_damage_is_noticed() {
    let scratch = Scratch::new("state");
    saved_state(&scratch, true);
    let shown = scratch.ok(&["state", "show", "state.json"]);
    assert!(shown.contains("example.tur"), "{shown}");
    let shown = scratch.ok(&["state", "show", "state.json", "--name", "example.tur"]);
    assert!(shown.contains("OFFERED TO"), "{shown}");
    assert!(shown.contains("Registered until"), "{shown}");
    assert!(shown.contains("www.example.tur, showing"), "{shown}");
    assert!(shown.contains("shop.example.tur, owned by"), "{shown}");
    let expected = Target::newest(site(1)).to_string();
    assert!(shown.contains(&expected), "{shown}");
    let history = scratch.json(&["state", "history", "state.json", "--name", "example.tur"]);
    let entries = history["history"].as_array().expect("a list");
    assert_eq!(entries.len(), 4);
    let other = ["state", "show", "state.json", "--name", "other.tur"];
    scratch.refused(&other, "TUR-NAMES-NAME-004");

    let changed = scratch
        .read("state.json")
        .replace("\"epoch\": 1", "\"epoch\": 2");
    std::fs::write(scratch.file("state.json"), changed).expect("written");
    let damaged = ["state", "show", "state.json"];
    scratch.refused(&damaged, "TUR-NAMES-LEDGER-005");
}

#[test]
fn a_command_that_makes_no_sense_is_a_usage_error() {
    let scratch = Scratch::new("usage");
    new_genesis(&scratch);
    let key = scratch.key(1);
    let start = ["op", "set-target", "--name", "a.tur.alt", "--key", &key];
    for rest in [
        // Neither a target nor none.
        vec!["--genesis", "genesis.json"],
        // Neither a state nor the epoch and version.
        vec!["--genesis", "genesis.json", "--none"],
        // Nothing says which ledger.
        vec!["--none"],
    ] {
        let mut args = start.to_vec();
        args.extend(["--out", "op.json"]);
        args.extend(rest);
        let result = scratch.run(&args);
        assert_eq!(result.status, 2, "{args:?}\n{}", result.stderr);
        assert!(result.stdout.is_empty());
        assert!(!scratch.file("op.json").exists());
    }
}

#[test]
fn every_code_is_listed() {
    let scratch = Scratch::new("codes");
    let report = scratch.json(&["codes"]);
    let codes = report["codes"].as_array().expect("a list");
    assert!(codes.len() > 50);
    let shown = scratch.ok(&["codes"]);
    assert_eq!(shown.lines().count(), codes.len());
}
