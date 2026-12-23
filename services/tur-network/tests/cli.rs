// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Tests that run the built `tur-network` binary in a state directory of
//! their own. Nothing here uses a network.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;
use tur_network::SiteSecret;
use tur_network::files::StateLock;
use tur_network::site::write_new_site_key;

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

    /// A path in the scratch directory, as an argument.
    fn argument(&self, name: &str) -> String {
        let path = self.path.join(name);
        path.to_str().expect("the path is UTF-8").to_owned()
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
    // The person is asked unless they say otherwise.
    assert_eq!(created["confirm"], Value::Bool(true));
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
    assert_eq!(invitations[1]["confirm"], Value::Bool(true));
    let unattended = scratch.json(&["invite", "create", "--role", "peer", "--no-confirm"]);
    assert_eq!(unattended["confirm"], Value::Bool(false));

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

    // Each part is changed alone, and an empty text removes the domain.
    let set = ["trust", "set", &node];
    let changed = scratch.json(&[&set[..], &["--abilities", "connect,blob-store"]].concat());
    assert_eq!(
        changed["entries"][0]["abilities"].to_string(),
        "[\"connect\",\"blob-store\"]"
    );
    let changed = scratch.json(&[&set[..], &["--domain", "home"]].concat());
    assert_eq!(text(&changed["entries"][0], "domain"), "home");
    let abilities = changed["entries"][0]["abilities"].as_array();
    assert_eq!(abilities.map(Vec::len), Some(2));
    let changed = scratch.json(&[&set[..], &["--domain", ""]].concat());
    assert_eq!(changed["entries"][0]["domain"], Value::Null);
    let wrong = scratch.run(&[&set[..], &["--abilities", "fly"]].concat());
    assert_eq!(wrong.status, 2);

    scratch.ok(&["trust", "revoke", &node]);
    let shown = scratch.ok(&["trust", "list"]);
    assert!(shown.contains("laptop [own-node] revoked"), "{shown}");
    let after = scratch.json(&["trust", "list"]);
    assert!(after["entries"][0]["revoked_at"].is_u64());
    scratch.refused(
        &["trust", "set", &node, "--domain", "home"],
        "TUR-NETWORK-PEER-002",
    );
}

#[test]
fn a_revocation_waits_for_the_other_computers_of_the_person() {
    let scratch = Scratch::new("revoke");
    let other = Scratch::new("revoke-other");
    let stolen = Scratch::new("revoke-stolen");
    scratch.ok(&["identity", "init"]);
    let other = text(&other.json(&["identity", "init"]), "node").to_owned();
    let stolen = text(&stolen.json(&["identity", "init"]), "node").to_owned();
    let entry = |node: &str| {
        format!(
            "{{\"node\":\"{node}\",\"label\":\"\",\"role\":\"own-node\",\
             \"abilities\":[\"connect\"],\"added_at\":5,\"revoked_at\":null}}"
        )
    };
    let entries = [entry(&other), entry(&stolen)].join(",");
    let list =
        format!("{{\"schema_version\":1,\"kind\":\"tur-network-trust\",\"entries\":[{entries}]}}");
    std::fs::write(scratch.state().join("trust.json"), list).expect("written");

    let revoked = scratch.json(&["trust", "revoke", &stolen]);
    let told = revoked["to_be_told"].as_array().expect("a list");
    assert_eq!(told.len(), 1);
    assert_eq!(told[0], other.as_str());
    let path = scratch.state().join("revocations.json");
    assert_eq!(mode(&path), 0o600);
    let stored = std::fs::read_to_string(&path).expect("read");
    let stored: Value = serde_json::from_str(&stored).expect("JSON");
    let outgoing = stored["outgoing"].as_array().expect("a list");
    assert_eq!(outgoing.len(), 1);
    assert_eq!(outgoing[0]["waiting"][0], other.as_str());
    let envelope = outgoing[0]["envelope"].to_string();
    assert!(envelope.contains(&stolen), "{envelope}");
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

#[test]
fn nothing_is_changed_while_another_program_holds_the_state() {
    let scratch = Scratch::new("locked");
    scratch.ok(&["identity", "init"]);
    scratch.ok(&["settings", "set", "max_peers", "7"]);
    let _lock = StateLock::acquire(&scratch.state()).expect("locked");
    let node = "a".repeat(52);
    let directory = scratch.argument("nowhere");
    let writing: [&[&str]; 12] = [
        &["identity", "init"],
        &["invite", "create", "--role", "peer"],
        &["trust", "set", &node, "--domain", "home"],
        &["trust", "revoke", &node],
        &["settings", "set", "max_peers", "8"],
        &["site", "create"],
        &["site", "publish", "bees", &directory],
        &["site", "name", "bees", &node],
        &["site", "import", &directory],
        &["site", "unpin", "bees"],
        &["site", "key", "import", &directory],
        &["store", "gc"],
    ];
    for command in writing {
        scratch.refused(command, "TUR-NETWORK-NODE-013");
    }
    let refused = scratch.run(&["settings", "set", "max_peers", "8"]);
    assert!(
        refused.stderr.contains("tur-networkd"),
        "{}",
        refused.stderr
    );
    // Reading needs no lock.
    let settings = scratch.json(&["settings", "show"]);
    assert_eq!(settings["max_peers"], 7);
    for reading in [
        ["identity", "show"],
        ["trust", "list"],
        ["site", "list"],
        ["store", "status"],
    ] {
        scratch.ok(&reading);
    }
}

#[test]
fn a_site_is_published_carried_and_read_elsewhere() {
    let scratch = Scratch::new("site");
    assert_eq!(scratch.ok(&["site", "list"]), "No site is known.\n");
    let created = scratch.json(&["site", "create", "--title", "Our bees"]);
    let site = text(&created, "site");
    assert!(site.starts_with('s'), "{site}");
    let key = scratch.state().join("sites").join(format!("{site}.key"));
    assert_eq!(mode(&key), 0o600);
    scratch.ok(&["site", "name", "bees", site]);
    scratch.refused(&["site", "show", "bees"], "TUR-NETWORK-SITE-013");
    scratch.refused(&["site", "show", "wasps"], "TUR-NETWORK-SITE-001");

    let pages = scratch.path.join("pages");
    std::fs::create_dir_all(pages.join("img")).expect("created");
    std::fs::write(pages.join("index.html"), "<h1>Bees</h1>\n").expect("written");
    std::fs::write(pages.join("img").join("bee.txt"), "bzz").expect("written");
    std::fs::write(pages.join("empty.txt"), "").expect("written");
    let pages_argument = scratch.argument("pages");
    let publish = ["site", "publish", "bees", &pages_argument];
    let first = scratch.json(&publish);
    assert_eq!(first["seq"], 1);
    assert_eq!(text(&first, "title"), "Our bees");
    assert_eq!(scratch.ok(&["site", "cat", "bees", "img/bee.txt"]), "bzz");
    assert_eq!(scratch.ok(&["site", "cat", "bees", "empty.txt"]), "");
    scratch.refused(&["site", "cat", "bees", "../sites"], "TUR-NETWORK-SITE-018");

    std::fs::write(pages.join("index.html"), "<h1>More bees</h1>\n").expect("written");
    let second = scratch.json(&publish);
    assert_eq!(second["seq"], 2);
    assert_ne!(second["root"], first["root"]);
    let shown = scratch.json(&["site", "show", "bees"]);
    assert_eq!(shown["root"], second["root"]);
    assert_eq!(shown["history"], 2);
    assert_eq!(shown["complete"], Value::Bool(true));
    let files = shown["files"].as_array().expect("a list");
    let paths: Vec<&str> = files.iter().map(|file| text(file, "path")).collect();
    assert_eq!(paths, ["empty.txt", "img/bee.txt", "index.html"]);
    let listed = scratch.ok(&["site", "list"]);
    assert!(listed.contains("version 2; own; named bees"), "{listed}");

    // The old page, its manifest and the old tree are not needed any more.
    let before = scratch.json(&["store", "status"]);
    assert_eq!(before["pins"].as_array().map(Vec::len), Some(1));
    let collected = scratch.json(&["store", "gc"]);
    assert!(collected["freed_bytes"].as_u64() > Some(0));
    let after = scratch.json(&["store", "status"]);
    let blobs = |status: &Value| status["blobs"].as_u64().expect("a number");
    assert_eq!(blobs(&after) + 3, blobs(&before));
    assert_eq!(scratch.json(&["store", "gc"])["freed_bytes"], 0);

    let package = scratch.argument("package");
    scratch.ok(&["site", "export", "bees", &package]);
    scratch.refused(
        &["site", "export", "bees", &package],
        "TUR-NETWORK-SITE-020",
    );
    let other = Scratch::new("site-elsewhere");
    let imported = other.json(&["site", "import", &package]);
    assert_eq!(imported["site"], created["site"]);
    assert_eq!(imported["root"], second["root"]);
    let page = other.ok(&["site", "cat", site, "index.html"]);
    assert_eq!(page, "<h1>More bees</h1>\n");

    // A copy goes when its person says so, and nothing of it is left.
    let third = Scratch::new("site-unpinned");
    third.ok(&["site", "import", &package]);
    let status = third.json(&["store", "status"]);
    assert_eq!(status["pins"][0]["withdrawn"], Value::Bool(false));
    assert_eq!(text(&status["pins"][0]["reason"], "type"), "fetched");
    let unpinned = third.json(&["site", "unpin", site]);
    assert!(unpinned["freed_bytes"].as_u64() > Some(0));
    assert_eq!(third.json(&["store", "status"])["blobs"], 0);
    third.refused(&["site", "unpin", site], "TUR-NETWORK-SITE-013");

    // Reading a site gives no right to publish it. The key does, and it is
    // moved by a command of its own.
    let publish_there = ["site", "publish", site, &pages_argument];
    other.refused(&publish_there, "TUR-NETWORK-SITE-002");
    let key_file = scratch.argument("bees.key");
    let printed = scratch.ok(&["site", "key", "export", "bees", &key_file]);
    let stored: Value =
        serde_json::from_str(&std::fs::read_to_string(&key_file).expect("read")).expect("JSON");
    assert!(!printed.contains(text(&stored, "seed")));
    other.ok(&["site", "key", "import", &key_file]);
    let third = other.json(&publish_there);
    assert_eq!(third["seq"], 3);
    assert_eq!(text(&third, "title"), "Our bees");
}

#[test]
fn what_must_not_be_published_is_named() {
    let scratch = Scratch::new("site-refused");
    let created = scratch.json(&["site", "create"]);
    let site = text(&created, "site");
    let pages = scratch.path.join("pages");
    std::fs::create_dir_all(&pages).expect("created");
    std::os::unix::fs::symlink("/etc/hostname", pages.join("link")).expect("linked");
    let result = scratch.run(&["site", "publish", site, &scratch.argument("pages")]);
    assert_eq!(result.status, 1);
    assert!(result.stderr.starts_with("TUR-NETWORK-SITE-016"));
    assert!(result.stderr.contains("pages/link"), "{}", result.stderr);

    // The state directory holds the keys.
    for directory in ["", "state", "state/sites"] {
        let directory = scratch.argument(directory);
        scratch.refused(
            &["site", "publish", site, &directory],
            "TUR-NETWORK-SITE-016",
        );
    }
    scratch.refused(
        &["site", "publish", site, &scratch.argument("nowhere")],
        "TUR-NETWORK-SITE-020",
    );
    let shown = scratch.json(&["site", "list"]);
    assert_eq!(shown["sites"][0]["seq"], Value::Null);
}

/// The key of a sealed site takes along what it is, also to a computer that has
/// nothing else of the site.
#[test]
fn a_site_key_that_is_exported_and_imported_still_says_sealed() {
    let scratch = Scratch::new("site-key-sealed");
    let secret = SiteSecret::of_sealed_site([5; 32]);
    let site = secret.site_id().to_string();
    // As the daemon writes it.
    let written = scratch.path.join("written.key");
    write_new_site_key(&written, &secret).expect("written");
    let imported = scratch.json(&["site", "key", "import", &scratch.argument("written.key")]);
    assert_eq!(text(&imported, "site"), site);
    assert_eq!(imported["sealed"], true);

    let carried = scratch.argument("carried.key");
    let printed = scratch.ok(&["site", "key", "export", &site, &carried]);
    assert!(printed.contains("sealed site"), "{printed}");
    let bytes = |path: &Path| std::fs::read(path).expect("read");
    assert_eq!(bytes(Path::new(&carried)), bytes(&written));

    let other = Scratch::new("site-key-sealed-other");
    let printed = other.ok(&["site", "key", "import", &carried]);
    assert!(printed.contains("sealed site"), "{printed}");
    let pages = other.path.join("pages");
    std::fs::create_dir_all(&pages).expect("created");
    std::fs::write(pages.join("index.html"), "<p>private").expect("written");
    let pages = other.argument("pages");
    other.refused(&["site", "publish", &site, &pages], "TUR-NETWORK-SEAL-006");
    // Nothing of it was stored on the way.
    assert_eq!(other.json(&["store", "status"])["blobs"], 0);

    // The key of an open site says nothing of the kind.
    let open = text(&other.json(&["site", "create"]), "site").to_owned();
    let file = other.argument("open.key");
    let exported = other.json(&["site", "key", "export", &open, &file]);
    assert_eq!(exported["sealed"], Value::Null);
    assert_eq!(other.json(&["site", "publish", &open, &pages])["seq"], 1);
}

/// Before its first version three things say that a site is sealed: its key, the
/// list of sealed sites, and what the daemon wrote beside the key. With the last
/// alone the site is still not published for everybody.
#[test]
fn a_site_that_is_marked_as_sealed_is_not_published_open() {
    let scratch = Scratch::new("site-marked");
    let created = scratch.json(&["site", "create"]);
    let site = text(&created, "site");
    let pages = scratch.path.join("pages");
    std::fs::create_dir_all(&pages).expect("created");
    std::fs::write(pages.join("index.html"), "<p>private").expect("written");
    let pages_argument = scratch.argument("pages");
    let publish = ["site", "publish", site, &pages_argument];
    let mark = scratch.state().join(format!("sites/{site}.sealed.json"));
    // Whatever is in it: that it is there is enough.
    std::fs::write(&mark, "{}").expect("written");
    scratch.refused(&publish, "TUR-NETWORK-SEAL-006");
    let shown = scratch.json(&["site", "list"]);
    assert_eq!(shown["sites"][0]["seq"], Value::Null);

    std::fs::remove_file(&mark).expect("removed");
    let first = scratch.json(&publish);
    assert_eq!(first["seq"], 1);
}
