// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The core of the TUR Naming System: a small replicated ledger that says who
//! owns which name, and the rules for names.
//!
//! A fixed set of **witnesses** puts signed **operations** into one order.
//! Everybody else is a **follower**: it fetches the ledger, verifies all of it
//! and trusts no witness's word. There is no token and no fee.
//!
//! This crate contains no sockets, no threads and no clock. Time is passed
//! in, events go in and actions come out, so everything in the library is
//! deterministic. The daemon `tur-networkd` carries it between computers.
//!
//! * [`ids`]: identifiers that are hashes.
//! * [`name`]: the text of a name.
//! * [`owner`]: owner keys, and owners of several keys.
//! * [`op`]: operations and their signatures.
//! * [`state`]: the names and what every operation does to them.
//! * [`record`]: the record of one name and its history.
//! * [`block`]: the genesis document, blocks, votes and statements.
//! * [`chain`]: the tree of blocks, and which of them are final.
//! * [`witness`]: proposing and voting.
//! * [`follower`]: fetching, verifying and asking.
//! * [`wire`]: the messages.
//! * [`snapshot`]: a verified state in a file.
//! * [`codes`]: the `TUR-NAMES-*` error-code registry.
//! * [`words`]: words for fingerprints.
//! * [`cli`]: the `tur-names` command line, which works offline.
//!
//! # What it cannot do
//!
//! * The witnesses are chosen by whoever writes the genesis document and never
//!   change. They are independent operators, not "nobody".
//! * If a third of them stops, nothing new becomes final. If a third or more
//!   is dishonest, two final histories are possible. A computer that sees
//!   both stops and has the proof.
//! * More than a third of them, two of four, can keep an operation out for as
//!   long as they like, and nothing shows who they are.
//! * A name can look like a real name of the DNS and has nothing to do with it.
//!
//! The README of the component has the whole list.

#![forbid(unsafe_code)]

/// Defines a field-less enum with a stable text form.
///
/// The generated type has `all()`, `as_str()` and `from_text()`, implements
/// `Display`, and is its text form in JSON.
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

            /// The stable text form used in JSON and on the command line.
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

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<$name, D::Error> {
                let text = <String as ::serde::Deserialize>::deserialize(deserializer)?;
                $name::from_text(&text)
                    .ok_or_else(|| ::serde::de::Error::custom("not one of the known words"))
            }
        }
    };
}

pub mod block;
pub mod chain;
pub mod cli;
pub mod codes;
pub mod follower;
pub mod ids;
pub mod name;
pub mod op;
pub mod owner;
pub mod parties;
pub mod record;
pub mod snapshot;
pub mod state;
pub mod wire;
pub mod witness;
pub mod words;

#[cfg(test)]
mod testing;

pub use block::Genesis;
pub use codes::{CodeEntry, NamesCode, NamesError, Severity};
pub use follower::Follower;
pub use ids::{
    BlockId, Commitment, HistoryHash, LedgerId, NameId, NoteHash, OpId, Salt, StateHash,
};
pub use name::Name;
pub use op::{Action, Operation, Pin, SignedOperation, Target};
pub use owner::{OwnerKey, OwnerSecret, OwnerSpec};
pub use state::State;
pub use witness::Witness;

/// Version of the JSON documents this crate writes.
pub const SCHEMA_VERSION: u32 = 1;
