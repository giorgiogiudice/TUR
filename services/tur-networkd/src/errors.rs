// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What can go wrong in the daemon and its command line.
//!
//! Conditions the core knows keep the core's codes
//! ([`tur_network::NetworkCode`]). The conditions that exist only because
//! there is a running program have the codes of [`ShellCode`]. The meaning of
//! a released code never changes.

use std::fmt;

use tur_network::{NetworkCode, NetworkError};

/// The codes of this program itself.
///
/// `DAEMON` is about starting and listening, `CTRL` about the control socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellCode {
    /// Another daemon uses the same state directory.
    AlreadyRunning,
    /// The program was started by root.
    RunningAsRoot,
    /// The transport derived another identity from the key than the core.
    IdentityMismatch,
    /// No socket could be bound.
    BindFailed,
    /// Participation is on, but nothing listens.
    NotListening,
    /// A relay in the settings has an address the transport cannot use.
    RelayUnusable,
    /// The gateway was to listen where other computers could reach it.
    GatewayNotLoopback,
    /// The socket of the gateway could not be bound.
    GatewayFailed,
    /// A line on the control socket is not a request of this version.
    RequestInvalid,
    /// No daemon answers.
    Unavailable,
    /// The control socket cannot be used safely.
    SocketUnusable,
    /// The daemon is busy with something that has to end first.
    Busy,
    /// Something that cannot happen did.
    Internal,
}

impl ShellCode {
    /// Every code, in the order of the declaration.
    pub const ALL: [ShellCode; 13] = [
        ShellCode::AlreadyRunning,
        ShellCode::RunningAsRoot,
        ShellCode::IdentityMismatch,
        ShellCode::BindFailed,
        ShellCode::NotListening,
        ShellCode::RelayUnusable,
        ShellCode::GatewayNotLoopback,
        ShellCode::GatewayFailed,
        ShellCode::RequestInvalid,
        ShellCode::Unavailable,
        ShellCode::SocketUnusable,
        ShellCode::Busy,
        ShellCode::Internal,
    ];

    /// The stable text of the code.
    pub const fn as_str(self) -> &'static str {
        match self {
            ShellCode::AlreadyRunning => "TUR-NETWORK-DAEMON-001",
            ShellCode::RunningAsRoot => "TUR-NETWORK-DAEMON-002",
            ShellCode::IdentityMismatch => "TUR-NETWORK-DAEMON-003",
            ShellCode::BindFailed => "TUR-NETWORK-DAEMON-004",
            ShellCode::NotListening => "TUR-NETWORK-DAEMON-005",
            ShellCode::RelayUnusable => "TUR-NETWORK-DAEMON-006",
            ShellCode::GatewayNotLoopback => "TUR-NETWORK-DAEMON-007",
            ShellCode::GatewayFailed => "TUR-NETWORK-DAEMON-008",
            ShellCode::RequestInvalid => "TUR-NETWORK-CTRL-001",
            ShellCode::Unavailable => "TUR-NETWORK-CTRL-002",
            ShellCode::SocketUnusable => "TUR-NETWORK-CTRL-003",
            ShellCode::Internal => "TUR-NETWORK-CTRL-004",
            ShellCode::Busy => "TUR-NETWORK-CTRL-005",
        }
    }

    /// What the person is told, and what they can do.
    pub const fn message(self) -> &'static str {
        match self {
            ShellCode::AlreadyRunning => {
                "TUR Network is already running for this state directory. Use the running one, or \
                 stop it first."
            }
            ShellCode::RunningAsRoot => {
                "TUR Network does not run as root. Start it as an ordinary user."
            }
            ShellCode::IdentityMismatch => {
                "The transport and the node do not agree on the identity of this computer, so \
                 nothing was started. Restore the key file from a backup."
            }
            ShellCode::BindFailed => {
                "TUR Network could not open its network socket. Check the address given with \
                 --bind; the daemon tries again by itself."
            }
            ShellCode::NotListening => {
                "TUR Network is switched on, but this computer does not listen. Set listen to true \
                 in the settings and start the daemon again."
            }
            ShellCode::RelayUnusable => {
                "A relay in the settings has an address that cannot be used. Correct it or remove \
                 it, and start the daemon again."
            }
            ShellCode::GatewayNotLoopback => {
                "The gateway is for the browser on this computer only, so its address must be a \
                 loopback address such as 127.0.0.1:8088. Nothing was started."
            }
            ShellCode::GatewayFailed => {
                "The gateway could not open its socket. Choose another port with --gateway."
            }
            ShellCode::RequestInvalid => "The request is not one this version understands.",
            ShellCode::Unavailable => {
                "The TUR Network daemon does not answer. Start it with \"tur-networkd run\"."
            }
            ShellCode::SocketUnusable => {
                "The control socket cannot be used. It must be in a directory of yours that nobody \
                 else can enter."
            }
            ShellCode::Busy => {
                "TUR Network is busy with something else. Try again when that is done."
            }
            ShellCode::Internal => "Something went wrong inside TUR Network. This is a bug.",
        }
    }
}

/// Why something was not done: a code, and a text for the person at this
/// computer. The text can name files, addresses and nodes, so it goes to that
/// person and never to the log or to another node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// A code of [`ShellCode`] or [`NetworkCode`].
    pub code: String,
    /// What happened and what can be done.
    pub message: String,
}

impl Failure {
    /// A failure with one of this program's own codes.
    pub fn new(code: ShellCode, detail: impl fmt::Display) -> Failure {
        Failure {
            code: code.as_str().to_owned(),
            message: format!("{} ({detail})", code.message()),
        }
    }
}

impl From<NetworkCode> for Failure {
    fn from(code: NetworkCode) -> Failure {
        let entry = code.entry();
        Failure {
            code: code.as_str().to_owned(),
            message: format!("{} {}", entry.user_message, entry.recovery_action),
        }
    }
}

impl From<NetworkError> for Failure {
    fn from(error: NetworkError) -> Failure {
        let mut failure = Failure::from(error.code);
        failure.message.push_str(&format!(" ({})", error.detail));
        failure
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}\n{}", self.code, self.message)
    }
}

impl std::error::Error for Failure {}

#[cfg(test)]
mod tests {
    use tur_core::{ErrorCode, Family};

    use super::*;

    #[test]
    fn every_code_is_valid_and_different_from_the_others() {
        for (index, code) in ShellCode::ALL.iter().enumerate() {
            let parsed = code.as_str().parse::<ErrorCode>().expect("a valid code");
            assert_eq!(parsed.family(), Family::Network);
            assert!(NetworkCode::from_text(code.as_str()).is_none(), "{code:?}");
            for other in &ShellCode::ALL[index + 1..] {
                assert_ne!(code.as_str(), other.as_str());
            }
        }
    }

    #[test]
    fn a_failure_of_the_core_keeps_its_code() {
        let failure = Failure::from(NetworkError::new(NetworkCode::PeerUnknown, "node x"));
        assert_eq!(failure.code, NetworkCode::PeerUnknown.as_str());
        assert!(failure.message.ends_with("(node x)"), "{failure}");
    }
}
