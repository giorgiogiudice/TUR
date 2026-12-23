// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Tests that run the built `tur-network` binary in a state directory of
//! their own. Nothing here uses a network.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

const BINARY: &str = env!("CARGO_BIN_EXE_tur-network");

/// A scratch directory removed on drop.
struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Scratch {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let process = std::process::id();
        let path = std::env::temp_dir().join(format!("tur-network-cli-{process}-{unique}-{label}"));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("the scratch directory is created");
        Scratch { path }
    }

    /// The state directory, which the program has to create itself.
    fn state(&self) -> PathBuf {
        self.path.join("state")
    }

    fn run(&self, args: &[&str]) -> Run {
        let output = Command::new(BINARY)
            .args(args)
            .arg("--state-dir")
            .arg(self.state())
            .env_clear()
            .output()
            .expect("the tur-network binary starts");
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

#[test]
fn the_identity_is_created_once() {
    let scratch = Scratch::new("identity");
    scratch.refused(&["identity", "show"], "TUR-NETWORK-NODE-001");

    let created = scratch.json(&["identity", "init"]);
    let node = text(&created, "node");
    assert_eq!(node.len(), 52);
    assert_eq!(text(&created, "kind"), "identity");
    let key = scratch.state().join("node-key.json");
    assert_eq!(mode(&key), 0o600);
    assert_eq!(mode(&scratch.state()), 0o700);

    assert_eq!(scratch.json(&["identity", "show"]), created);
    let shown = scratch.ok(&["identity", "show"]);
    assert!(shown.contains(node), "{shown}");

    let before = std::fs::read_to_string(&key).expect("read");
    scratch.refused(&["identity", "init"], "TUR-NETWORK-NODE-002");
    assert_eq!(std::fs::read_to_string(&key).expect("read"), before);

    // The secret is in the file and nowhere else.
    let document: Value = serde_json::from_str(&before).expect("JSON");
    let seed = text(&document, "seed");
    assert_eq!(seed.len(), 64);
    assert!(!shown.contains(seed));
    assert!(!created.to_string().contains(seed));
}

#[test]
fn a_key_that_others_can_read_is_refused() {
    let scratch = Scratch::new("permissions");
    scratch.ok(&["identity", "init"]);
    let key = scratch.state().join("node-key.json");
    let open = std::fs::Permissions::from_mode(0o644);
    std::fs::set_permissions(&key, open).expect("mode set");
    scratch.refused(&["identity", "show"], "TUR-NETWORK-NODE-003");
}

#[test]
fn an_invitation_gives_a_ticket_once() {
    let scratch = Scratch::new("invite");
    let create = ["invite", "create", "--role", "peer", "--minutes", "30"];
    scratch.refused(&create, "TUR-NETWORK-NODE-001");
    let identity = scratch.json(&["identity", "init"]);

    let created = scratch.json(&create);
    let ticket = text(&created, "ticket");
    assert!(ticket.starts_with("tur-pair:"));
    assert_eq!(text(&created, "role"), "peer");
    let file = scratch.state().join("invitations.json");
    assert_eq!(mode(&file), 0o600);

    let inspected = scratch.json(&["ticket", "inspect", ticket]);
    assert_eq!(inspected["inviter"], identity["node"]);
    assert_eq!(inspected["expires_at"], created["expires_at"]);
    assert_eq!(inspected["expired"], Value::Bool(false));

    // The secret is in the file and in the ticket. Inspecting never shows it.
    let stored = std::fs::read_to_string(&file).expect("read");
    let stored: Value = serde_json::from_str(&stored).expect("JSON");
    let secret = text(&stored["invitations"][0], "secret");
    assert_eq!(secret.len(), 32);
    assert!(!inspected.to_string().contains(secret));
    let shown = scratch.ok(&["ticket", "inspect", ticket]);
    assert!(shown.contains(text(&identity, "node")), "{shown}");
    assert!(!shown.contains(secret));

    // A second invitation is kept beside the first.
    let own = [
        "invite", "create", "--role", "own-node", "--label", "laptop",
    ];
    let printed = scratch.ok(&own);
    assert!(printed.starts_with("tur-pair:"), "{printed}");
    let stored = std::fs::read_to_string(&file).expect("read");
    let stored: Value = serde_json::from_str(&stored).expect("JSON");
    let invitations = stored["invitations"].as_array().expect("a list");
    assert_eq!(invitations.len(), 2);
    assert_eq!(text(&invitations[1], "label"), "laptop");

    let damaged = &ticket[..ticket.len() - 1];
    scratch.refused(&["ticket", "inspect", damaged], "TUR-NETWORK-PAIR-006");
}

#[test]
fn the_trust_list_is_shown_and_changed() {
    let scratch = Scratch::new("trust");
    assert_eq!(scratch.ok(&["trust", "list"]), "No node is trusted.\n");
    let empty = scratch.json(&["trust", "list"]);
    assert_eq!(empty["entries"], Value::Array(Vec::new()));

    let node = "a".repeat(52);
    scratch.refused(&["trust", "revoke", &node], "TUR-NETWORK-PEER-001");
    scratch.refused(&["trust", "revoke", "somebody"], "TUR-NETWORK-NODE-011");

    std::fs::create_dir_all(scratch.state()).expect("created");
    let list = format!(
        "{{\"schema_version\":1,\"kind\":\"tur-network-trust\",\"entries\":[{{\
         \"node\":\"{node}\",\"label\":\"laptop\",\"role\":\"own-node\",\
         \"abilities\":[\"connect\"],\"added_at\":5,\"revoked_at\":null}}]}}"
    );
    std::fs::write(scratch.state().join("trust.json"), list).expect("written");
    let shown = scratch.ok(&["trust", "list"]);
    assert!(shown.contains("laptop [own-node] may: connect"), "{shown}");
    scratch.ok(&["trust", "revoke", &node]);
    let shown = scratch.ok(&["trust", "list"]);
    assert!(shown.contains("laptop [own-node] revoked"), "{shown}");
    let after = scratch.json(&["trust", "list"]);
    assert!(after["entries"][0]["revoked_at"].is_u64());
}

#[test]
fn the_settings_start_switched_off() {
    let scratch = Scratch::new("settings");
    let settings = scratch.json(&["settings", "show"]);
    for name in ["enabled", "listen", "lan_discovery"] {
        assert_eq!(settings[name], Value::Bool(false), "{name}");
    }
    assert_eq!(settings["relays"], Value::Array(Vec::new()));

    scratch.ok(&["settings", "set", "enabled", "true"]);
    let settings = scratch.json(&["settings", "show"]);
    assert_eq!(settings["enabled"], Value::Bool(true));
    assert_eq!(settings["listen"], Value::Bool(false));
    scratch.refused(
        &["settings", "set", "enabled", "perhaps"],
        "TUR-NETWORK-NODE-010",
    );
    assert_eq!(scratch.json(&["settings", "show"]), settings);
}

#[test]
fn usage_errors_version_and_codes() {
    let scratch = Scratch::new("usage");
    let version = scratch.ok(&["--version"]);
    let expected = format!("tur-network {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(version, expected);

    for wrong in [
        vec!["no-such-command"],
        vec!["invite", "create"],
        vec!["invite", "create", "--role", "peer", "--minutes", "0"],
        vec!["invite", "create", "--role", "friend"],
    ] {
        let result = scratch.run(&wrong);
        assert_eq!(result.status, 2, "{wrong:?}");
        assert!(result.stdout.is_empty(), "{wrong:?}");
    }

    let codes = scratch.json(&["codes"]);
    let list = codes["codes"].as_array().expect("a list");
    assert!(list.len() > 40);
    assert!(scratch.ok(&["codes"]).contains("TUR-NETWORK-PAIR-007"));

    // Without --state-dir and without a home directory there is no place for
    // the files, and none is made up.
    let output = Command::new(BINARY)
        .args(["identity", "init"])
        .env_clear()
        .output()
        .expect("the tur-network binary starts");
    assert_eq!(output.status.code(), Some(2));
}
