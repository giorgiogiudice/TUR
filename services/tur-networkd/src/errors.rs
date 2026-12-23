// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What can go wrong in the daemon and its command line.
//!
//! Conditions the core knows keep the core's codes
//! ([`tur_network::NetworkCode`]), and what the ledger of names refuses keeps
//! the codes of that library ([`tur_names::NamesCode`]). The conditions that
//! exist only because there is a running program have the codes of
//! [`ShellCode`]. The meaning of a released code never changes.

use std::fmt;

use tur_names::{NamesCode, NamesError};
use tur_network::{NetworkCode, NetworkError};

/// The codes of this program itself.
///
/// `DAEMON` is about starting and listening, `CTRL` about the control socket,
/// `NAMES` about the ledger of names ([`crate::names`]).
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
    /// Something that cannot be undone was asked for without a word that it is
    /// meant.
    NotConfirmed,
    /// The daemon was started without a ledger of names.
    NamesOff,
    /// The genesis document of the ledger cannot be read.
    NamesLedgerUnusable,
    /// The daemon was to be a witness and its key is not one.
    NamesNotAWitness,
    /// The blocks a witness has stored are damaged.
    NamesStateDamaged,
    /// A text is not the address of a witness.
    NamesContactInvalid,
    /// There is no address of this witness here.
    NamesContactUnknown,
    /// Nothing is known here about an operation.
    NamesOperationUnknown,
    /// Whether an operation is recorded was not decided in time.
    NamesUndecided,
    /// It is too long ago that the witnesses confirmed what is here.
    NamesStale,
    /// A name shows no site.
    NamesNoSite,
    /// The site a name shows is not on this computer.
    NamesSiteMissing,
    /// The version a name shows is not on this computer.
    NamesVersionMissing,
    /// The witness could not write to the disk and stopped.
    NamesWitnessStopped,
    /// There is something in the store of a witness of this ledger already.
    NamesWitnessExists,
    /// Something that cannot happen did.
    Internal,
}

impl ShellCode {
    /// Every code, in the order of the declaration.
    pub const ALL: [ShellCode; 28] = [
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
        ShellCode::NotConfirmed,
        ShellCode::NamesOff,
        ShellCode::NamesLedgerUnusable,
        ShellCode::NamesNotAWitness,
        ShellCode::NamesStateDamaged,
        ShellCode::NamesContactInvalid,
        ShellCode::NamesContactUnknown,
        ShellCode::NamesOperationUnknown,
        ShellCode::NamesUndecided,
        ShellCode::NamesStale,
        ShellCode::NamesNoSite,
        ShellCode::NamesSiteMissing,
        ShellCode::NamesVersionMissing,
        ShellCode::NamesWitnessStopped,
        ShellCode::NamesWitnessExists,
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
            ShellCode::NotConfirmed => "TUR-NETWORK-CTRL-006",
            ShellCode::NamesOff => "TUR-NETWORK-NAMES-001",
            ShellCode::NamesLedgerUnusable => "TUR-NETWORK-NAMES-002",
            ShellCode::NamesNotAWitness => "TUR-NETWORK-NAMES-003",
            ShellCode::NamesStateDamaged => "TUR-NETWORK-NAMES-004",
            ShellCode::NamesContactInvalid => "TUR-NETWORK-NAMES-005",
            ShellCode::NamesContactUnknown => "TUR-NETWORK-NAMES-006",
            ShellCode::NamesOperationUnknown => "TUR-NETWORK-NAMES-007",
            ShellCode::NamesUndecided => "TUR-NETWORK-NAMES-008",
            ShellCode::NamesStale => "TUR-NETWORK-NAMES-009",
            ShellCode::NamesNoSite => "TUR-NETWORK-NAMES-010",
            ShellCode::NamesSiteMissing => "TUR-NETWORK-NAMES-011",
            ShellCode::NamesVersionMissing => "TUR-NETWORK-NAMES-012",
            ShellCode::NamesWitnessStopped => "TUR-NETWORK-NAMES-013",
            ShellCode::NamesWitnessExists => "TUR-NETWORK-NAMES-014",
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
            ShellCode::NotConfirmed => {
                "Nothing was changed, because this cannot be undone. If you want it, ask again \
                 with --yes."
            }
            ShellCode::NamesOff => {
                "This computer follows no ledger of names. Start the daemon with \
                 --names-ledger and the genesis document of a ledger."
            }
            ShellCode::NamesLedgerUnusable => {
                "The genesis document of the ledger cannot be read. Check the file given \
                 with --names-ledger. Nothing was started."
            }
            ShellCode::NamesNotAWitness => {
                "This computer is not a witness of this ledger: its node is not in the \
                 genesis document. It can follow the ledger without --names-witness. \
                 Nothing was started or changed."
            }
            ShellCode::NamesStateDamaged => {
                "What this witness has stored is damaged. Nothing was started. Never \
                 restore an old copy. You can delete the directory \"witness\" of this \
                 ledger and start again: the witness is then silent until it can vote \
                 without contradicting itself. Do not use \"names witness-init\" for that."
            }
            ShellCode::NamesContactInvalid => {
                "This is not the address of a witness. It has the form NODE@ADDRESS, such \
                 as the identifier of the node, @ and 192.0.2.7:4433; several addresses are \
                 separated by commas."
            }
            ShellCode::NamesContactUnknown => "This computer has no address of that witness.",
            ShellCode::NamesOperationUnknown => {
                "This computer knows nothing about this operation. It remembers what was \
                 submitted here since it was started. Submit the operation again: if it is \
                 recorded already, you are told so at once."
            }
            ShellCode::NamesUndecided => {
                "It is not decided yet what becomes of this operation. This computer goes \
                 on trying."
            }
            ShellCode::NamesStale => {
                "The witnesses have not confirmed for a while what this computer knows \
                 about names, so the name could show something else by now. Check the \
                 connection to the network and \"names status\"."
            }
            ShellCode::NamesNoSite => "This name shows no site.",
            ShellCode::NamesSiteMissing => {
                "The site this name shows is not on this computer. Fetch it with \"site fetch\"."
            }
            ShellCode::NamesVersionMissing => {
                "This name shows one version of a site, and that version is not on this computer."
            }
            ShellCode::NamesWitnessStopped => {
                "The witness on this computer could not save what it has to remember, so it \
                 stopped voting. Make sure that there is room on the disk and start the \
                 daemon again."
            }
            ShellCode::NamesWitnessExists => {
                "This node was started as a witness of this ledger before, or was made ready \
                 for it. Nothing was changed. Start it as it is: if something is missing, it \
                 is silent until it can vote without contradicting itself."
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
    /// A code of [`ShellCode`], [`NetworkCode`] or [`NamesCode`].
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

impl Failure {
    /// Something that cannot be undone was not done yet. `consequences` says
    /// what the person has to know first.
    pub fn unconfirmed(consequences: &str) -> Failure {
        let code = ShellCode::NotConfirmed;
        Failure {
            code: code.as_str().to_owned(),
            message: format!("{consequences}\n{}", code.message()),
        }
    }
}

impl From<ShellCode> for Failure {
    fn from(code: ShellCode) -> Failure {
        Failure {
            code: code.as_str().to_owned(),
            message: code.message().to_owned(),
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

impl From<NamesCode> for Failure {
    fn from(code: NamesCode) -> Failure {
        let entry = code.entry();
        Failure {
            code: code.as_str().to_owned(),
            message: format!("{} {}", entry.user_message, entry.recovery_action),
        }
    }
}

impl From<NamesError> for Failure {
    fn from(error: NamesError) -> Failure {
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
            assert!(NamesCode::from_text(code.as_str()).is_none(), "{code:?}");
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
