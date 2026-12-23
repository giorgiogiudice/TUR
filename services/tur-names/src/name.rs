// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The text of a name.
//!
//! A name is two or more labels joined by `.`, at most 253 characters in all.
//! A label has 1 to 63 characters of `a-z`, `0-9` and `-`, and neither begins
//! nor ends with `-`. Names are compared exactly. Nothing here changes a
//! text into a valid name: upper case is refused, and only the command line
//! turns what a person typed into lower case first.
//!
//! There are no other letters in this version. Many characters of Unicode look
//! like each other, so that two different names could look the same, and
//! what to do about that is not decided. A label such as `xn--…` is accepted
//! like any other and is never shown as what it would mean in the DNS.
//!
//! **A name here is not a name of the DNS**, even if it looks like one. Who
//! owns `example.ai` on a TUR ledger has nothing to do with who owns it on the
//! internet.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::codes::{NamesCode, NamesError};
use crate::ids::{LedgerId, NameId, sha_256};

/// The longest name, in characters.
pub const MAX_NAME: usize = 253;

/// The longest label, in characters.
pub const MAX_LABEL: usize = 63;

/// A valid name.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Name(String);

/// Whether a text is a valid label.
pub fn is_label(text: &str) -> bool {
    let known = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    !text.is_empty()
        && text.len() <= MAX_LABEL
        && text.bytes().all(known)
        && !text.starts_with('-')
        && !text.ends_with('-')
        // `xn--` and all others of this form are reserved (RFC 5890).
        // Programs show them as the letters they stand for.
        && text.get(2..4) != Some("--")
}

/// Whether a text can be an open suffix: one label or several.
pub fn is_suffix(text: &str) -> bool {
    text.len() < MAX_NAME && text.split('.').all(is_label)
}

impl Name {
    /// The name with this text.
    ///
    /// # Errors
    ///
    /// [`NamesCode::NameInvalid`] if the text is not exactly a valid name.
    pub fn parse(text: &str) -> Result<Name, NamesError> {
        let invalid = |detail: &str| Err(NamesError::new(NamesCode::NameInvalid, detail));
        if text.len() > MAX_NAME {
            return invalid("a name has at most 253 characters");
        }
        if !text.split('.').all(is_label) {
            return invalid(
                "each part of a name has 1 to 63 characters of a-z, 0-9 and -, and does not begin \
                 or end with -",
            );
        }
        if !text.contains('.') {
            return invalid("a name has at least two parts, joined by a dot");
        }
        Ok(Name(text.to_owned()))
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The labels, from the left.
    pub fn labels(&self) -> impl Iterator<Item = &str> {
        self.0.split('.')
    }

    /// Everything after the first label. It need not be a name itself: for
    /// `example.tur` it is `tur`.
    pub fn after_first_label(&self) -> &str {
        self.0.split_once('.').map_or("", |(_, rest)| rest)
    }

    /// The name one label above this one, if that is a name.
    pub fn parent(&self) -> Option<Name> {
        Name::parse(self.after_first_label()).ok()
    }

    /// Whether this is below another name, by one label or more.
    pub fn is_below(&self, above: &Name) -> bool {
        self.as_str()
            .strip_suffix(above.as_str())
            .is_some_and(|rest| rest.ends_with('.'))
    }

    /// Whether this name is exactly one label below another.
    pub fn is_child_of(&self, parent: &Name) -> bool {
        self.after_first_label() == parent.0
    }

    /// The identifier of this name on a ledger.
    pub fn id(&self, ledger: &LedgerId) -> NameId {
        NameId::from_bytes(sha_256(&[ledger.as_bytes(), self.0.as_bytes()]))
    }
}

impl TryFrom<String> for Name {
    type Error = NamesError;

    fn try_from(text: String) -> Result<Name, NamesError> {
        Name::parse(&text)
    }
}

impl From<Name> for String {
    fn from(name: Name) -> String {
        name.0
    }
}

impl FromStr for Name {
    type Err = NamesError;

    fn from_str(text: &str) -> Result<Name, NamesError> {
        Name::parse(text)
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Name({})", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> Name {
        Name::parse(text).expect("a valid name")
    }

    #[test]
    fn ordinary_names_are_accepted() {
        let label = "a".repeat(63);
        let long = format!("{label}.tur");
        for text in [
            "a.b",
            "mycompany.ai",
            "0.1",
            "a-b.c-d.e",
            "a--b.tur",
            "abc--d.tur",
            long.as_str(),
        ] {
            assert_eq!(name(text).as_str(), text);
        }
        // Three labels of 63 and one of 61, with the dots, are 253.
        let longest = format!("{label}.{label}.{label}.{}", "b".repeat(61));
        assert_eq!(longest.len(), MAX_NAME);
        assert_eq!(name(&longest).labels().count(), 4);
        assert!(Name::parse(&format!("{longest}b")).is_err());
    }

    #[test]
    fn everything_else_is_refused() {
        let label = "a".repeat(64);
        let long = format!("{label}.tur");
        for text in [
            "",
            ".",
            "tur",
            "a.",
            ".a",
            "a..b",
            "-a.tur",
            "a-.tur",
            "a.-b",
            "a.b-",
            "A.tur",
            "a.TUR",
            "xn--mnchen-3ya.tur",
            "ab--c.tur",
            "a.xn--p1ai",
            "a b.tur",
            "a_b.tur",
            " a.tur",
            "a.tur ",
            "a.tur\n",
            "a\0.tur",
            "é.tur",
            "а.tur",
            "a/b.tur",
            long.as_str(),
        ] {
            let error = Name::parse(text).expect_err("not a name");
            assert_eq!(error.code, NamesCode::NameInvalid, "{text:?}");
        }
    }

    #[test]
    fn a_suffix_has_one_label_or_more() {
        for text in ["tur", "tur.alt", "a.b.c"] {
            assert!(is_suffix(text), "{text}");
        }
        for text in ["", ".", ".alt", "alt.", "a..b", "Tur", "xn--p1ai"] {
            assert!(!is_suffix(text), "{text}");
        }
    }

    #[test]
    fn a_child_is_exactly_one_label_below() {
        let parent = name("example.tur");
        assert!(name("www.example.tur").is_child_of(&parent));
        for other in [
            "example.tur",
            "a.www.example.tur",
            "wwwexample.tur",
            "www.example.ai",
            "www.xexample.tur",
        ] {
            assert!(!name(other).is_child_of(&parent), "{other}");
        }
        assert_eq!(name("www.example.tur").parent(), Some(parent));
        assert_eq!(name("example.tur").parent(), None);
        assert_eq!(name("example.tur").after_first_label(), "tur");
    }

    #[test]
    fn the_identifier_belongs_to_one_name_on_one_ledger() {
        let one = LedgerId::from_bytes([1; 32]);
        let other = LedgerId::from_bytes([2; 32]);
        let id = name("a.tur").id(&one);
        assert_eq!(id, name("a.tur").id(&one));
        assert_ne!(id, name("b.tur").id(&one));
        assert_ne!(id, name("a.tur").id(&other));
    }

    #[test]
    fn a_name_in_json_is_checked() {
        let read: Name = serde_json::from_str("\"a.tur\"").expect("a name");
        assert_eq!(read, name("a.tur"));
        assert_eq!(serde_json::to_string(&read).expect("written"), "\"a.tur\"");
        assert!(serde_json::from_str::<Name>("\"A.tur\"").is_err());
    }
}
