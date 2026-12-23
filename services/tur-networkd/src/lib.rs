// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The daemon of TUR Network.
//!
//! The crate `tur-network` decides everything a node does, and does nothing
//! itself. This crate is the program around it: it carries bytes between nodes
//! with `iroh` (QUIC connections that are dialled by public key), keeps the
//! state files, and answers the person's programs on a Unix socket.
//!
//! # What the daemon never does
//!
//! * **It opens no network socket before the settings `enabled` and `listen`
//!   are both true.** Until then it runs and answers on the control socket, and
//!   that is all. [`transport::Transport`] exists only in between, and its
//!   constructor is the one place that opens a socket to other computers. The
//!   gateway for browsers is a TCP socket of its own. It exists only if the
//!   daemon was started with `--gateway`, and only on a loopback address, so
//!   no other computer reaches it. See [`gateway`].
//! * **It contacts no server that is not in its own settings**: no relay, no
//!   discovery service, no name server but those of the system. A relay another
//!   node names is used only if it is in the settings too. There are no default
//!   servers. See [`transport`].
//! * **It logs no secret and no message.** The kinds of values that can be in a
//!   log line leave no room for one. See [`log`].
//! * **It follows no ledger of names unless it is told to**, and it accepts
//!   connections of strangers only as a witness of one. It never has the key of
//!   a person who owns a name. See [`names`].
//! * **It never shows a sealed site to a browser**, and it tells no log, no
//!   error and no status the read key of one. A key is written down only when
//!   the person asks for it. See [`sealed`].
//! * **It does not run as root**, except with a switch that is there for tests
//!   in network namespaces. See [`config::refuse_root`].
//!
//! # How it is built
//!
//! One task owns the node ([`daemon`]) and is the only one that calls it.
//! Everything else sends it events over bounded channels: a task for each
//! connection and each stream ([`links`]), one that accepts connections
//! ([`transport`]), one for each client of the control socket
//! ([`control_server`]). Long work on files, such as publishing a directory,
//! is done in threads of its own ([`sites`], [`store`]), and the gateway reads
//! the store without asking the node ([`gateway`]). The ledger of names has a
//! task of its own, which shares the socket and nothing else ([`names`]). The
//! actions the node answers with are carried out in their order before the next
//! event is looked at, so a change of the state is on disk before anything that
//! follows from it is sent.

#![forbid(unsafe_code)]

pub mod address;
pub mod cli;
mod cli_names;
mod cli_sealed;
pub mod client;
pub mod config;
pub mod control;
pub mod control_names;
pub mod control_server;
pub mod core_glue;
pub mod daemon;
pub mod errors;
pub mod gateway;
pub mod links;
pub mod log;
pub mod mailbox;
pub mod names;
pub mod notices;
pub mod sealed;
pub mod sites;
pub mod store;
pub mod transport;

#[cfg(test)]
mod testing;

pub use config::Config;
pub use daemon::run;
pub use errors::{Failure, ShellCode};
