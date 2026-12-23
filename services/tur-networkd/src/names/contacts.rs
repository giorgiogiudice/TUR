// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Where the witnesses of a ledger can be reached.
//!
//! The genesis document says who the witnesses are, and not where. Nothing
//! here looks for them: a person gets the address of a witness from somebody
//! and enters it. The form is
//!
//! ```text
//! <node identifier>@<address>[,<address>…]
//! ```
//!
//! with addresses as `status` shows them, such as `192.0.2.7:4433`,
//! `[2001:db8::7]:4433` or the URL of a relay. A relay is used only if it is
//! also in the settings of this computer, as for every other node.
//!
//! A wrong address can keep a witness from being found and nothing else. The
//! connection proves which node answers, and nothing is told to another one.

use std::collections::BTreeMap;
use std::fmt;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use tur_network::record::{AddrHint, MAX_HINTS};
use tur_network::{NetworkError, NodeId};

use super::store::{NAMES_DIRECTORY, read_document, write_document};
use crate::errors::{Failure, ShellCode};

/// The file in the directory for names.
const CONTACTS_FILE: &str = "contacts.json";

/// How many addresses are kept. A ledger has at most 64 witnesses, and one
/// file serves every ledger this computer has followed.
pub const MAX_CONTACTS: usize = 256;

/// The longest text of a contact, in bytes.
const MAX_TEXT: usize = 8 * 1024;

/// A witness and its addresses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contact {
    /// The witness.
    pub node: NodeId,
    /// Where it can be reached: one address or several.
    pub hints: Vec<AddrHint>,
}

fn invalid(detail: impl fmt::Display) -> Failure {
    Failure::new(ShellCode::NamesContactInvalid, detail)
}

impl FromStr for Contact {
    type Err = Failure;

    fn from_str(text: &str) -> Result<Contact, Failure> {
        let text = text.trim();
        if text.len() > MAX_TEXT {
            return Err(invalid("it is too long"));
        }
        let (node, addresses) = text
            .split_once('@')
            .ok_or_else(|| invalid("there is no @ in it"))?;
        let node = node.parse::<NodeId>().map_err(invalid)?;
        let mut hints: Vec<AddrHint> = Vec::new();
        for address in addresses.split(',') {
            let hint = hint(address.trim())?;
            if !hints.contains(&hint) {
                hints.push(hint);
            }
        }
        if hints.len() > MAX_HINTS {
            return Err(invalid(format!("at most {MAX_HINTS} addresses")));
        }
        Ok(Contact { node, hints })
    }
}

fn hint(text: &str) -> Result<AddrHint, Failure> {
    let hint = match text.parse::<SocketAddr>() {
        Ok(address) => AddrHint::Direct {
            addr: address.to_string(),
        },
        Err(_) if text.starts_with("https://") || text.starts_with("http://") => AddrHint::Relay {
            url: text.to_owned(),
        },
        Err(_) => return Err(invalid(format!("{text:?} is no address with a port"))),
    };
    hint.validate().map_err(invalid)?;
    Ok(hint)
}

impl fmt::Display for Contact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@", self.node)?;
        for (position, hint) in self.hints.iter().enumerate() {
            if position > 0 {
                f.write_str(",")?;
            }
            match hint {
                AddrHint::Direct { addr } => f.write_str(addr)?,
                AddrHint::Relay { url } => f.write_str(url)?,
            }
        }
        Ok(())
    }
}

/// The addresses that are saved.
#[derive(Debug)]
pub struct Contacts {
    path: PathBuf,
    known: BTreeMap<NodeId, Contact>,
}

impl Contacts {
    /// Reads the file. If it is damaged there are no addresses, and the reason
    /// is returned as well: the person can enter them again.
    pub fn open(state_dir: &Path) -> (Contacts, Option<NetworkError>) {
        let path = state_dir.join(NAMES_DIRECTORY).join(CONTACTS_FILE);
        let (texts, error) = match read_document::<Vec<String>>(&path) {
            Ok(texts) => (texts.unwrap_or_default(), None),
            Err(error) => (Vec::new(), Some(error)),
        };
        let known = texts
            .iter()
            .filter_map(|text| text.parse::<Contact>().ok())
            .map(|contact| (contact.node, contact))
            .collect();
        (Contacts { path, known }, error)
    }

    /// The address of a witness.
    pub fn get(&self, node: &NodeId) -> Option<&Contact> {
        self.known.get(node)
    }

    /// All addresses, in the order of the nodes.
    pub fn iter(&self) -> impl Iterator<Item = &Contact> {
        self.known.values()
    }

    /// Adds an address or replaces the one there was, and saves it.
    ///
    /// # Errors
    ///
    /// [`ShellCode::NamesContactInvalid`] if there are too many;
    /// `STATE_UNWRITABLE` of the core, and then nothing has changed.
    pub fn add(&mut self, contact: Contact) -> Result<(), Failure> {
        let mut known = self.known.clone();
        known.insert(contact.node, contact);
        if known.len() > MAX_CONTACTS {
            return Err(invalid(format!("there are {MAX_CONTACTS} already")));
        }
        self.replace(known)
    }

    /// Forgets the address of a node, and saves that.
    ///
    /// # Errors
    ///
    /// [`ShellCode::NamesContactUnknown`]; `STATE_UNWRITABLE` of the core, and
    /// then nothing has changed.
    pub fn remove(&mut self, node: &NodeId) -> Result<(), Failure> {
        let mut known = self.known.clone();
        if known.remove(node).is_none() {
            return Err(ShellCode::NamesContactUnknown.into());
        }
        self.replace(known)
    }

    fn replace(&mut self, known: BTreeMap<NodeId, Contact>) -> Result<(), Failure> {
        let texts: Vec<String> = known.values().map(Contact::to_string).collect();
        write_document(&self.path, &texts)?;
        self.known = known;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use tur_network::NodeSecret;

    use super::*;
    use crate::testing::Scratch;

    fn node(number: u8) -> NodeId {
        NodeSecret::from_seed([number; 32]).node_id()
    }

    #[test]
    fn a_contact_is_a_node_and_its_addresses() {
        for addresses in [
            "192.0.2.7:4433",
            "[2001:db8::7]:4433",
            "https://relay.example/",
            "192.0.2.7:4433,[2001:db8::7]:4433,https://relay.example/",
        ] {
            let text = format!("{}@{addresses}", node(1));
            let contact: Contact = text.parse().expect("a contact");
            assert_eq!(contact.node, node(1));
            assert_eq!(contact.to_string(), text);
        }
        let twice = format!(" {}@192.0.2.7:1, 192.0.2.7:1 ", node(1));
        let contact: Contact = twice.parse().expect("a contact");
        assert_eq!(contact.hints.len(), 1);
    }

    #[test]
    fn everything_else_is_refused() {
        let node = node(1);
        for wrong in [
            String::new(),
            "@".to_owned(),
            node.to_string(),
            format!("{node}@"),
            format!("{node}@192.0.2.7"),
            format!("{node}@relay.example:80"),
            format!("{node}@192.0.2.7:1,"),
            format!("{node}@ftp://relay.example/"),
            format!("x{node}@192.0.2.7:1"),
            format!("{node}@{}", "192.0.2.7:1,".repeat(1_000)),
        ] {
            let failure = wrong.parse::<Contact>().expect_err("refused");
            assert_eq!(
                failure.code,
                ShellCode::NamesContactInvalid.as_str(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn contacts_are_kept() {
        let scratch = Scratch::new("names-contacts");
        let (mut contacts, error) = Contacts::open(scratch.path());
        assert_eq!(error, None);
        assert_eq!(contacts.iter().count(), 0);
        let contact = |number: u8, port: u16| -> Contact {
            format!("{}@192.0.2.7:{port}", node(number))
                .parse()
                .expect("a contact")
        };
        contacts.add(contact(1, 1)).expect("added");
        contacts.add(contact(2, 2)).expect("added");
        contacts.add(contact(1, 3)).expect("replaced");
        contacts.remove(&node(2)).expect("removed");
        let failure = contacts.remove(&node(2)).expect_err("not there");
        assert_eq!(failure.code, ShellCode::NamesContactUnknown.as_str());

        let (contacts, error) = Contacts::open(scratch.path());
        assert_eq!(error, None);
        assert_eq!(contacts.get(&node(1)), Some(&contact(1, 3)));
        assert_eq!(contacts.iter().count(), 1);

        std::fs::write(&contacts.path, "nonsense").expect("written");
        let (contacts, error) = Contacts::open(scratch.path());
        assert!(error.is_some());
        assert_eq!(contacts.iter().count(), 0);
    }
}
