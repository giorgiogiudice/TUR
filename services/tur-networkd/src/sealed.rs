// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Sealed sites, as far as they are the business of the program around the
//! node (`docs/architecture/tur-network-private-data.md`, section 7).
//!
//! The core seals, opens, hands out keys and says what is wrong. Two duties are
//! left to the daemon (7.1), and both are done in [`crate::daemon`]:
//!
//! * **No version is signed before its read key is on the disk.** A version
//!   whose key is lost with a crash could never be read by anybody. So the
//!   write of `sealed-keys.json` and `sealed-sites.json` is checked before
//!   anything is sealed and once more before the version is signed. If it
//!   fails, the command fails and nothing is published.
//! * **A sealed site is never published as an open one.** Before its first
//!   version only `sealed-sites.json` says that it is sealed. If that file is
//!   lost, nothing in the core would stop the site from being published for
//!   everybody. So the daemon writes the fact down a second time, in a [`Mark`]
//!   beside the secret key of the site. The file of that key says it as well,
//!   and wherever the key goes it goes along: the core signs no open version
//!   with such a key. The mark is needed for the title and the directory.
//!
//! # What cannot be undone
//!
//! Taking a reader away, sealing everything again, giving up a copy that can be
//! read, and settings that delete something are refused until the person says
//! that they are meant. The texts that tell the consequences are here.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tur_network::files::{check_header, from_document, read_optional, to_document, write_atomic};
use tur_network::site::{load_site_key, site_key_path};
use tur_network::{NetworkCode, NetworkError, NodeState, SCHEMA_VERSION, SiteId};

use crate::errors::Failure;
use crate::sites::Meter;

const MARK_KIND: &str = "tur-networkd-sealed-site";

/// What happens if a reader is taken away. The words are those of section 11 of
/// the design.
pub const READER_REMOVED: &str = "This node is no longer given keys for this site. It keeps \
    everything it has fetched, and the keys to everything that is in the site now. It will not \
    be able to read what you publish from the next version on, except for parts that are the \
    same as in a version it could read. To change the keys of everything, use `site reseal`; \
    that sends the whole site to every host again.";

/// What is added for a node that gets every key anyway.
pub const STILL_A_READER: &str = "But this is a node of yours with the ability seal-keys, so it \
    is still given the keys of every sealed site. To end that, set its abilities with `peer set`.";

/// What happens if sealed sites are hosted for fewer nodes.
pub const HOSTING_NARROWED: &str = "The copies of sealed sites that are kept here for nodes the \
    new setting leaves out are deleted at once. If one of them is the last copy, the site is \
    lost.";

/// What happens if read keys are not kept any more.
pub const KEYS_FORGOTTEN: &str = "The read keys of all sealed sites that are not published here \
    are deleted at once. Those sites cannot be read here any more until somebody gives this node \
    a key again. The keys of the sites that are published here stay.";

/// What happens if the copy of a sealed site that can be read is given up.
pub const KEYS_UNPINNED: &str = "Your copy of this sealed site can be read here. Its read keys \
    are deleted with it. Afterwards the site can be read here again only if the node of its \
    publisher still exists and still gives this node a key, or with a read key that was printed \
    for the epoch the site is in. A copy on another node is of no use without a key.";

/// What sealing everything again costs. `bytes` is the size of the version that
/// is there now.
pub fn reseal_cost(bytes: u64) -> String {
    format!(
        "Every file of the site is sealed again with other keys, stored again, and sent again to \
         every node that keeps a copy or reads the site: now that is about {bytes} bytes for each \
         of them. Nodes that no longer get a key cannot read any of the new version. What they \
         have fetched before, they keep."
    )
}

// ----- The mark -----------------------------------------------------------

/// The second place where it is written down that a site of this computer is
/// sealed, with what the daemon needs to publish it again. The title is here
/// because the site book is where the titles of open sites are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    schema_version: u32,
    kind: String,
    /// The site.
    pub site: SiteId,
    /// The title that the next version has if the person gives no other one.
    pub title: String,
    /// The directory of the last version.
    pub directory: Option<String>,
}

/// Where the mark of a site is.
pub fn mark_path(state: &Path, site: &SiteId) -> PathBuf {
    site_key_path(state, site).with_extension("sealed.json")
}

impl Mark {
    /// A mark. It is on the disk after [`Mark::save`].
    pub fn new(site: SiteId, title: &str, directory: Option<&str>) -> Mark {
        Mark {
            schema_version: SCHEMA_VERSION,
            kind: MARK_KIND.to_owned(),
            site,
            title: title.to_owned(),
            directory: directory.map(str::to_owned),
        }
    }

    /// The mark of a site, or `None` if it has none.
    ///
    /// # Errors
    ///
    /// `NetworkCode::{StateUnreadable, StateInvalid}`. Whoever publishes then
    /// has to stop: a mark that cannot be read is still one.
    pub fn load(state: &Path, site: &SiteId) -> Result<Option<Mark>, NetworkError> {
        let Some(text) = read_optional(&mark_path(state, site))? else {
            return Ok(None);
        };
        let mark: Mark = from_document(&text)?;
        check_header(mark.schema_version, &mark.kind, MARK_KIND)?;
        if mark.site != *site {
            return Err(NetworkError::new(
                NetworkCode::StateInvalid,
                format!("the mark of {site} is that of another site"),
            ));
        }
        Ok(Some(mark))
    }

    /// Writes it to the state directory.
    ///
    /// # Errors
    ///
    /// `NetworkCode::StateUnwritable`.
    pub fn save(&self, state: &Path) -> Result<(), NetworkError> {
        write_atomic(&mark_path(state, &self.site), &to_document(self)?)
    }

    /// Removes the mark of a site that was not created after all.
    pub fn remove(state: &Path, site: &SiteId) -> io::Result<()> {
        fs::remove_file(mark_path(state, site))
    }
}

// ----- What the node knows -------------------------------------------------

/// The sealed sites the node knows: those that are published here, and those
/// whose newest record or whose copy is sealed.
pub fn known(state: &NodeState) -> BTreeSet<SiteId> {
    let own = state.sealed_sites.iter().map(|(site, _)| *site);
    let kept = state.pins.iter().filter(|pin| pin.sealed);
    let recorded = state.sites.sites().filter(|site| {
        let newest = state.sites.newest(site);
        newest.is_some_and(|(record, _)| record.sealed.is_some())
    });
    own.chain(kept.map(|pin| pin.reason.site()))
        .chain(recorded)
        .collect()
}

/// Whether the secret key of a site was made for a sealed site. False if there
/// is no such key here.
///
/// # Errors
///
/// Those of `load_site_key`, but for a key that is not here.
pub fn key_says_sealed(directory: &Path, site: &SiteId) -> Result<bool, NetworkError> {
    match load_site_key(&site_key_path(directory, site)) {
        Ok(secret) => Ok(secret.is_sealed()),
        Err(error) if error.code == NetworkCode::SiteKeyMissing => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether a site of this computer is sealed. Everything that says so is asked:
/// its key, its mark, the list of the node and the newest record.
///
/// # Errors
///
/// * `NetworkCode::SealHistoryInvalid` if the site is said to be sealed and has
///   an open version.
/// * Those of [`Mark::load`] and [`key_says_sealed`].
pub fn is_sealed(state: &NodeState, directory: &Path, site: &SiteId) -> Result<bool, Failure> {
    let marked = Mark::load(directory, site)?.is_some() || key_says_sealed(directory, site)?;
    let entered = state.sealed_sites.get(site).is_some();
    match state.sites.newest(site) {
        Some((record, _)) if record.sealed.is_some() => Ok(true),
        Some(_) if marked || entered => Err(NetworkError::new(
            NetworkCode::SealHistoryInvalid,
            "the site is to be sealed, and its newest version is open",
        )
        .into()),
        Some(_) => Ok(false),
        None => Ok(marked || entered),
    }
}

/// The failure of a request that would have published something, if the read key
/// could not be written.
pub fn nothing_published(mut failure: Failure) -> Failure {
    failure.message.push_str(
        " The read key of the site has to be on the disk before a version is signed, so nothing \
         was published.",
    );
    failure
}

/// The failure of a request about a site that is not sealed.
pub fn not_sealed(site: &SiteId) -> Failure {
    let detail = format!("{site} is not a sealed site");
    NetworkError::new(NetworkCode::SiteUnknown, detail).into()
}

// ----- Work ----------------------------------------------------------------

/// A directory that is to be sealed as the next version of a site.
#[derive(Debug, Clone)]
pub struct Sealing {
    /// The site.
    pub site: SiteId,
    /// The directory, as the person gave it.
    pub directory: String,
    /// The title of the version.
    pub title: String,
    /// Counts what is done.
    pub meter: Arc<Meter>,
}

#[cfg(test)]
mod tests {
    use tur_network::SiteSecret;
    use tur_network::site::{sign_version, write_new_site_key};

    use super::*;
    use crate::testing::Scratch;

    const NOW: u64 = 1_800_000_000;

    #[test]
    fn a_mark_says_that_a_site_is_sealed_when_nothing_else_does() {
        let scratch = Scratch::new("sealed-mark");
        let directory = scratch.path();
        let secret = SiteSecret::from_seed([1; 32]);
        let site = secret.site_id();
        let mut state = NodeState::default();
        assert_eq!(is_sealed(&state, directory, &site), Ok(false));
        assert_eq!(Mark::load(directory, &site), Ok(None));

        let mark = Mark::new(site, "Notes", Some("/home/a b"));
        mark.save(directory).expect("written");
        let path = mark_path(directory, &site);
        assert_eq!(path.parent(), site_key_path(directory, &site).parent());
        // The command line of the core looks for it in the same place.
        let looked_for = tur_network::site::sealed_mark_path(directory, &site);
        assert_eq!(path, looked_for);
        assert_eq!(Mark::load(directory, &site), Ok(Some(mark)));
        assert_eq!(is_sealed(&state, directory, &site), Ok(true));

        // The mark of another site is not taken for none, and neither is a
        // damaged one.
        let other = SiteSecret::from_seed([2; 32]).site_id();
        fs::copy(&path, mark_path(directory, &other)).expect("copied");
        assert!(is_sealed(&state, directory, &other).is_err());
        fs::write(&path, "nonsense").expect("written");
        assert!(is_sealed(&state, directory, &site).is_err());

        // A site with an open version is not sealed afterwards.
        Mark::new(site, "", None).save(directory).expect("written");
        let root = tur_network::ContentId::of(b"root");
        let (envelope, _) = sign_version(&secret, None, root, "", NOW).expect("signed");
        state.sites.insert(&envelope, NOW).expect("accepted");
        let refused = is_sealed(&state, directory, &site).expect_err("refused");
        assert_eq!(refused.code, NetworkCode::SealHistoryInvalid.as_str());
        Mark::remove(directory, &site).expect("removed");
        assert_eq!(is_sealed(&state, directory, &site), Ok(false));
        assert!(known(&state).is_empty());
    }

    #[test]
    fn a_key_says_that_its_site_is_sealed_when_nothing_else_does() {
        let scratch = Scratch::new("sealed-key");
        let directory = scratch.path();
        let state = NodeState::default();
        for (number, expected) in [(1, true), (2, false)] {
            let secret = if expected {
                SiteSecret::of_sealed_site([number; 32])
            } else {
                SiteSecret::from_seed([number; 32])
            };
            let site = secret.site_id();
            assert_eq!(key_says_sealed(directory, &site), Ok(false));
            let path = site_key_path(directory, &site);
            write_new_site_key(&path, &secret).expect("written");
            assert_eq!(key_says_sealed(directory, &site), Ok(expected));
            assert_eq!(is_sealed(&state, directory, &site), Ok(expected));
            // Whoever cannot read the key does not guess.
            fs::write(&path, "nonsense").expect("written");
            assert!(is_sealed(&state, directory, &site).is_err());
        }
    }

    #[test]
    fn the_warning_about_a_reader_says_what_it_keeps() {
        assert!(READER_REMOVED.contains("It keeps everything it has fetched, and the keys"));
        assert!(READER_REMOVED.contains("except for parts that are the same as in a version"));
        assert!(!READER_REMOVED.contains("  ") && !KEYS_UNPINNED.contains("  "));
        assert!(reseal_cost(12_345).contains("about 12345 bytes for each"));
    }
}
