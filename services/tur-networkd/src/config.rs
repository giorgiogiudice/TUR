// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What the daemon is started with, and the check that it is not root.

use std::ffi::OsStr;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use iroh::tls::CaTlsConfig;
use tur_network::NodeId;

use crate::errors::{Failure, ShellCode};

/// What the daemon is started with. The settings of the person, such as
/// whether to take part at all and which relays to use, are not here: they
/// are in the settings file of the state directory.
#[derive(Debug, Clone)]
pub struct Config {
    /// The directory of the state files.
    pub state_dir: PathBuf,
    /// The path of the control socket.
    pub control: PathBuf,
    /// The one address to listen on. Without it, every IPv4 address and, where
    /// there is IPv6, every IPv6 address, on a port the system chooses.
    pub bind: Option<SocketAddr>,
    /// Where a browser on this computer can read sites. Without it, nowhere. It
    /// has to be a loopback address; see [`crate::gateway`].
    pub gateway: Option<SocketAddr>,
    /// A PEM file with certificates to accept for relays, in addition to those
    /// of the public authorities. For a relay with a certificate of its own.
    pub relay_ca: Option<PathBuf>,
    /// Whether to tell peers loopback addresses and to dial them. For tests on
    /// one computer.
    pub allow_loopback: bool,
    /// Whether root may run the daemon. For tests in network namespaces only.
    pub allow_root: bool,
    /// Whether the log has whole node identifiers instead of fingerprints.
    pub verbose_ids: bool,
    /// What this node calls itself when it pairs. The other person sees it.
    pub label: String,
    /// The ledger of names to follow. Without it, nothing of that runs.
    pub names: Option<NamesConfig>,
    /// What only tests change.
    #[doc(hidden)]
    pub testing: Testing,
}

/// How long a name is served in the browser after the witnesses last confirmed
/// what is known here, in seconds, unless the person says otherwise.
pub const DEFAULT_MAX_STALE: u64 = 600;

/// The ledger of names this computer follows. See [`crate::names`].
#[derive(Debug, Clone)]
pub struct NamesConfig {
    /// The file with the genesis document.
    pub ledger: PathBuf,
    /// Whether to be a witness. The key of this node has to be in the genesis
    /// document. Without a record of its votes it is silent at first, unless
    /// [`crate::names::init_witness`] was used before its first start.
    pub witness: bool,
    /// Addresses of witnesses to add to those that are saved, in the form of
    /// [`crate::names::contacts::Contact`].
    pub contacts: Vec<String>,
    /// How many seconds after the last confirmation the gateway still serves
    /// a name.
    pub max_stale: u64,
}

impl NamesConfig {
    /// Follows the ledger with this genesis document and does nothing else.
    pub fn new(ledger: PathBuf) -> NamesConfig {
        NamesConfig {
            ledger,
            witness: false,
            contacts: Vec::new(),
            max_stale: DEFAULT_MAX_STALE,
        }
    }
}

/// The bodies of frames that were sent or received, each with the other node.
#[doc(hidden)]
pub type Recording = Mutex<Vec<(NodeId, Vec<u8>)>>;

/// What only tests change. No argument and no setting leads here.
#[doc(hidden)]
#[derive(Debug, Clone, Default)]
pub struct Testing {
    /// Open no UDP socket at all, so that no direct address exists that could
    /// be told to anybody, and everything goes through a relay.
    pub relay_only: bool,
    /// How to check the certificate of a relay, instead of the usual way. The
    /// setting that accepts any certificate exists only when iroh is built
    /// with its `test-utils` feature, which only the tests of this crate do.
    pub relay_tls: Option<CaTlsConfig>,
    /// Add every line of the log to this text too, so that a test can search
    /// what the daemon has logged.
    pub log: Option<&'static Mutex<String>>,
    /// Keep every frame here, so that a test can search what the daemon has
    /// sent and received. On the wire it is encrypted.
    pub frames: Option<&'static Recording>,
}

impl Config {
    /// A configuration with these two paths and nothing out of the ordinary.
    pub fn new(state_dir: PathBuf, control: PathBuf) -> Config {
        Config {
            state_dir,
            control,
            bind: None,
            gateway: None,
            relay_ca: None,
            allow_loopback: false,
            allow_root: false,
            verbose_ids: false,
            label: String::new(),
            names: None,
            testing: Testing::default(),
        }
    }
}

/// The state directory for these values of `XDG_STATE_HOME` and `HOME`, the
/// same one the `tur-network` program uses. A relative path counts as not set.
pub fn default_state_dir(state_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    absolute(state_home)
        .or_else(|| absolute(home).map(|home| home.join(".local").join("state")))
        .map(|base| base.join("tur-network"))
}

/// The control socket for this value of `XDG_RUNTIME_DIR`. A relative path
/// counts as not set.
pub fn default_control(runtime_dir: Option<&OsStr>) -> Option<PathBuf> {
    absolute(runtime_dir).map(|base| base.join("tur-network").join("control.sock"))
}

fn absolute(value: Option<&OsStr>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
}

/// The effective user identifier of this process.
///
/// It is read from `/proc/self/status`, because the call that returns it is
/// not in the standard library.
///
/// # Errors
///
/// [`ShellCode::RunningAsRoot`] if it cannot be found out: the answer is then
/// taken to be the worst one.
pub fn effective_uid() -> Result<u32, Failure> {
    let status = fs::read_to_string(Path::new("/proc/self/status")).map_err(|error| {
        Failure::new(
            ShellCode::RunningAsRoot,
            format!("cannot read /proc/self/status: {error}"),
        )
    })?;
    parse_effective_uid(&status).ok_or_else(|| {
        Failure::new(
            ShellCode::RunningAsRoot,
            "/proc/self/status does not name the user",
        )
    })
}

/// The second number of the `Uid:` line: real, effective, saved, filesystem.
fn parse_effective_uid(status: &str) -> Option<u32> {
    let line = status.lines().find_map(|line| line.strip_prefix("Uid:"))?;
    line.split_whitespace().nth(1)?.parse::<u32>().ok()
}

/// Refuses to go on as root.
///
/// # Errors
///
/// [`ShellCode::RunningAsRoot`].
pub fn refuse_root(uid: u32, allow_root: bool) -> Result<(), Failure> {
    if uid == 0 && !allow_root {
        return Err(Failure::new(
            ShellCode::RunningAsRoot,
            "the effective user identifier is 0",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_effective_user_is_the_second_number() {
        let status =
            "Name:\ttur-networkd\nUmask:\t0022\nUid:\t1000\t0\t1000\t1000\nGid:\t5\t6\t7\t8\n";
        assert_eq!(parse_effective_uid(status), Some(0));
        let status = "Uid:\t0\t1000\t0\t0\n";
        assert_eq!(parse_effective_uid(status), Some(1000));
        for wrong in ["", "Uid:\n", "Uid:\t1000\n", "Uid:\t1\tx\n", "Gid:\t1\t2\n"] {
            assert_eq!(parse_effective_uid(wrong), None, "{wrong:?}");
        }
        assert!(effective_uid().is_ok());
    }

    #[test]
    fn root_is_refused_unless_allowed() {
        assert!(refuse_root(0, false).is_err());
        assert!(refuse_root(0, true).is_ok());
        assert!(refuse_root(1000, false).is_ok());
    }

    #[test]
    fn the_paths_follow_the_xdg_rules() {
        let text = |value: &'static str| Some(OsStr::new(value));
        assert_eq!(
            default_state_dir(text("/s"), text("/h")),
            Some(PathBuf::from("/s/tur-network"))
        );
        assert_eq!(
            default_state_dir(text("relative"), text("/h")),
            Some(PathBuf::from("/h/.local/state/tur-network"))
        );
        assert_eq!(default_state_dir(None, None), None);
        assert_eq!(
            default_control(text("/run/user/1")),
            Some(PathBuf::from("/run/user/1/tur-network/control.sock"))
        );
        assert_eq!(default_control(text("relative")), None);
        assert_eq!(default_control(None), None);
    }

    #[test]
    fn nothing_for_tests_is_on_by_default() {
        let config = Config::new(PathBuf::from("/s"), PathBuf::from("/c"));
        assert!(!config.allow_loopback);
        assert!(!config.allow_root);
        assert!(config.gateway.is_none());
        assert!(config.relay_ca.is_none());
        assert!(config.names.is_none());
        assert!(!config.testing.relay_only);
        assert!(config.testing.relay_tls.is_none());
        assert!(config.testing.log.is_none());
        assert!(config.testing.frames.is_none());
    }
}
