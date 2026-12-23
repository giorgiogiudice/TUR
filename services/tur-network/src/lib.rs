// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The core of TUR Network, without a network.
//!
//! Every participating computer is a **node** with a key pair as its
//! identity; another node is a **peer**. Nodes know each other by pairing and
//! admit nobody else.
//!
//! This crate contains no sockets, no threads, no clock and no randomness of
//! its own. Time and random bytes are passed in, so everything in the library
//! is deterministic; the only files it touches are those of its state
//! directory, site packages and stored blobs. A transport turns what happens
//! on the network into [`node::Event`]s and carries out the [`node::Action`]s
//! it is given back; the one that exists is the daemon in
//! `services/tur-networkd`.
//!
//! * [`encoding`]: hexadecimal and base32, with strict decoders.
//! * [`identity`]: node identifiers, the secret key and its file.
//! * [`envelope`]: the one signed container for every signed statement.
//! * [`record`]: address records, grants and revocations.
//! * [`trust`]: the trust list.
//! * [`revocation`]: telling the other nodes of the same person who was revoked.
//! * [`pairing`]: invitations, tickets and the two sides of pairing.
//! * [`wire`]: frames, protocol names and the opening exchange.
//! * [`admission`]: who may open which protocol, and how often strangers may
//!   try to pair.
//! * [`budget`]: how much a trusted node may ask of this one.
//! * [`message`]: messages, the outbox and the inbox.
//! * [`backoff`]: waiting between attempts, and the state of one connection.
//! * [`content`]: content by its hash, chunks and manifests.
//! * [`blobstore`]: where blobs are kept, and which of them.
//! * [`site`]: sites, their keys, signed versions, withdrawals and names.
//! * [`package`]: a whole site in a directory, to carry on any medium.
//! * [`exchange`]: what nodes say to each other about blobs and sites.
//! * [`seal`]: the cryptography of sealed sites. An experiment.
//! * [`sealed`]: sites that their hosts cannot read. An experiment.
//! * [`sealkeys`]: the read keys of sealed sites, and who is given them.
//! * [`fetch`]: fetching a site from whoever has it.
//! * [`hosting`]: copies on other nodes, and how many hosts answer for theirs.
//! * [`settings`]: the settings, all of which start switched off.
//! * [`node`]: the node itself, which joins all of the above.
//! * [`files`]: how state files are read and written.
//! * [`codes`]: the `TUR-NETWORK-*` error-code registry.
//! * [`cli`]: the `tur-network` command line.
//!
//! Everything here is tested in memory and with a simulated network, not
//! between real computers.

#![forbid(unsafe_code)]

/// Defines a field-less enum with a stable text form.
///
/// The generated type has `all()`, `as_str()` and `from_text()`, implements
/// `Display`, and serialises as its text form.
macro_rules! string_enum {
    (
        $(#[$enum_meta:meta])*
        $vis:vis enum $name:ident {
            $(
                $(#[$variant_meta:meta])*
                $variant:ident => $text:literal
            ),+ $(,)?
        }
    ) => {
        $(#[$enum_meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis enum $name {
            $(
                $(#[$variant_meta])*
                $variant
            ),+
        }

        impl $name {
            /// Every value, in declaration order.
            pub const fn all() -> &'static [$name] {
                &[$($name::$variant),+]
            }

            /// The stable text form used in JSON output and on the command line.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            /// Parses the stable text form. Returns `None` for anything else.
            pub fn from_text(text: &str) -> Option<$name> {
                $name::all().iter().copied().find(|value| value.as_str() == text)
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl ::serde::Serialize for $name {
            fn serialize<S: ::serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }
    };
}

pub mod admission;
pub mod backoff;
pub mod blobstore;
pub mod budget;
pub mod cli;
pub mod codes;
pub mod content;
pub mod encoding;
pub mod envelope;
pub mod exchange;
pub mod fetch;
pub mod files;
pub mod hosting;
pub mod identity;
mod keys;
pub mod message;
pub mod node;
pub mod package;
pub mod pairing;
pub mod record;
pub mod revocation;
pub mod seal;
pub mod sealed;
pub mod sealkeys;
pub mod settings;
pub mod site;
pub mod trust;
pub mod wire;

#[cfg(test)]
mod testing;

pub use codes::{CodeEntry, NetworkCode, NetworkError, Severity};
pub use content::ContentId;
pub use identity::{NodeId, NodeSecret};
pub use node::{Action, Command, Event, Node, NodeState, Notice, SealedCommand, StateFile};
pub use site::{SiteId, SiteSecret};

/// Version of the JSON documents this crate writes.
pub const SCHEMA_VERSION: u32 = 1;
