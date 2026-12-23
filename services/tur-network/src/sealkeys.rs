// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The read keys a node holds, and what it knows of the sealed sites it
//! publishes.
//!
//! **An experiment, for test data only** (see [`crate::seal`]).
//!
//! | File | Type | Secret |
//! |---|---|---|
//! | `sealed-keys.json` | [`SealedKeys`] | yes: whoever has it can read the sites |
//! | `sealed-sites.json` | [`SealedSites`] | no key, but it says who the readers are |
//!
//! A key is in `sealed-keys.json` only if it fits the signed record of its
//! site and epoch. The one exception is the publisher's own next key. It has to
//! be on the disk **before** the record that commits to it is signed, or a
//! crash would leave a version that nobody can read. Until then it is in no
//! grant, because there is no record to send with it.
//!
//! A [`PrintedKey`] is a read key as a text for paper.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::SCHEMA_VERSION;
use crate::codes::{NetworkCode, NetworkError};
use crate::content::sha_256;
use crate::encoding::{base32_decode, base32_encode};
use crate::files::{check_header, from_document, to_document};
use crate::identity::NodeId;
use crate::seal::{Generation, ReadKey};
use crate::sealed::check_read_key;
use crate::site::{SiteId, SiteRecord};

/// The `kind` of the file with the read keys.
pub const SEALED_KEYS_KIND: &str = "tur-network-sealed-keys";

/// The `kind` of the file about the sealed sites that are published here.
pub const SEALED_SITES_KIND: &str = "tur-network-sealed-sites";

/// The most read keys a node keeps.
pub const MAX_READ_KEYS: usize = 4096;

/// The most readers of one site.
pub const MAX_READERS: usize = 256;

fn unusable(detail: impl Into<String>) -> NetworkError {
    NetworkError::new(NetworkCode::SealKeyFileUnusable, detail)
}

fn invalid(detail: &str) -> NetworkError {
    NetworkError::new(NetworkCode::StateInvalid, detail)
}

/// A read key that is held, and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HeldKey {
    key: ReadKey,
    /// The node that gave it. None if it was made here or typed in.
    from: Option<NodeId>,
    at: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyEntry {
    site: SiteId,
    epoch: u64,
    key: ReadKey,
    from: Option<NodeId>,
    at: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeysFile {
    schema_version: u32,
    kind: String,
    keys: Vec<KeyEntry>,
}

/// The read keys this node holds. The debug form does not show them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SealedKeys {
    keys: BTreeMap<(SiteId, u64), HeldKey>,
}

impl SealedKeys {
    /// The read key for an epoch of a site.
    pub fn get(&self, site: &SiteId, epoch: u64) -> Option<&ReadKey> {
        self.keys.get(&(*site, epoch)).map(|held| &held.key)
    }

    /// The read key for a version, if it is held and fits its record.
    pub fn for_record(&self, record: &SiteRecord) -> Option<&ReadKey> {
        let epoch = record.sealed.as_ref()?.epoch;
        self.get(&record.site, epoch)
            .filter(|key| check_read_key(record, key).is_ok())
    }

    /// For which sites and epochs a key is held.
    pub fn epochs(&self) -> impl Iterator<Item = (SiteId, u64)> {
        self.keys.keys().copied()
    }

    /// The node that gave a key. None also if it was made here or typed in.
    pub fn giver(&self, site: &SiteId, epoch: u64) -> Option<NodeId> {
        self.keys.get(&(*site, epoch)).and_then(|held| held.from)
    }

    /// The highest epoch of a site for which a key is held.
    fn newest(&self, site: &SiteId) -> Option<(u64, &ReadKey)> {
        self.keys
            .range((*site, 0)..=(*site, u64::MAX))
            .next_back()
            .map(|((_, epoch), held)| (*epoch, &held.key))
    }

    /// Takes a key after comparing it with the signed record it is for. One
    /// that is held already stays as it is. Returns whether it is new.
    ///
    /// # Errors
    ///
    /// Those of [`check_read_key`]; [`NetworkCode::SealHistoryInvalid`] if
    /// another key is held for that epoch, which only a publisher that signed
    /// two keys for one epoch can cause; and
    /// [`NetworkCode::SealKeyFileUnusable`] if there is no room for it.
    /// Nothing is changed then.
    pub(crate) fn take(
        &mut self,
        record: &SiteRecord,
        key: &ReadKey,
        from: Option<NodeId>,
        at: u64,
    ) -> Result<bool, NetworkError> {
        check_read_key(record, key)?;
        let epoch = record.sealed.as_ref().map_or(0, |sealed| sealed.epoch);
        self.insert(record.site, epoch, key, from, at)
    }

    /// Notes the key that the next version of an own site is to have. It has to
    /// be on the disk before that version is signed.
    fn prepare(
        &mut self,
        site: SiteId,
        epoch: u64,
        key: &ReadKey,
        at: u64,
    ) -> Result<(), NetworkError> {
        self.insert(site, epoch, key, None, at).map(|_| ())
    }

    fn insert(
        &mut self,
        site: SiteId,
        epoch: u64,
        key: &ReadKey,
        from: Option<NodeId>,
        at: u64,
    ) -> Result<bool, NetworkError> {
        if let Some(held) = self.get(&site, epoch) {
            if held == key {
                return Ok(false);
            }
            return Err(NetworkError::new(
                NetworkCode::SealHistoryInvalid,
                format!("another key is held for epoch {epoch} of {site}"),
            ));
        }
        if self.keys.len() >= MAX_READ_KEYS {
            return Err(unusable(format!(
                "{MAX_READ_KEYS} read keys are held already"
            )));
        }
        let key = key.clone();
        self.keys.insert((site, epoch), HeldKey { key, from, at });
        Ok(true)
    }

    /// Drops every key for which `unwanted` says so. Returns whether there was
    /// one.
    pub(crate) fn drop_where(&mut self, unwanted: impl Fn(&SiteId, u64) -> bool) -> bool {
        let before = self.keys.len();
        self.keys.retain(|(site, epoch), _| !unwanted(site, *epoch));
        self.keys.len() < before
    }

    /// The JSON document of the keys. **It holds them in the clear.** Whoever
    /// asks for it clears it when it is written.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no keys cause.
    pub fn to_json(&self) -> Result<String, NetworkError> {
        to_document(&KeysFile {
            schema_version: SCHEMA_VERSION,
            kind: SEALED_KEYS_KIND.to_owned(),
            keys: self
                .keys
                .iter()
                .map(|((site, epoch), held)| KeyEntry {
                    site: *site,
                    epoch: *epoch,
                    key: held.key.clone(),
                    from: held.from,
                    at: held.at,
                })
                .collect(),
        })
    }

    /// Reads the document of [`SealedKeys::to_json`].
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SealKeyFileUnusable`]. The detail quotes nothing.
    pub fn from_json(text: &str) -> Result<SealedKeys, NetworkError> {
        let file: KeysFile = from_document(text).map_err(|error| unusable(error.detail))?;
        check_header(file.schema_version, &file.kind, SEALED_KEYS_KIND)
            .map_err(|error| unusable(error.detail))?;
        if file.keys.len() > MAX_READ_KEYS {
            return Err(unusable("there are too many keys"));
        }
        let mut keys = SealedKeys::default();
        for entry in file.keys {
            let held = HeldKey {
                key: entry.key,
                from: entry.from,
                at: entry.at,
            };
            let place = (entry.site, entry.epoch);
            if entry.epoch == 0 || keys.keys.insert(place, held).is_some() {
                return Err(unusable("a key is there twice or has no epoch"));
            }
        }
        Ok(keys)
    }

    /// Reads the file with the keys. If it is not there, no keys are held.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SealKeyFileUnusable`] if its group or other users have
    /// access to it, if it cannot be read, or if its content is not valid.
    pub fn load(path: &Path) -> Result<SealedKeys, NetworkError> {
        let failed =
            |error: io::Error| unusable(format!("cannot read {}: {error}", path.display()));
        let mut file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(SealedKeys::default());
            }
            Err(error) => return Err(failed(error)),
        };
        // Of the open file, so that it is the one that is read.
        let metadata = file.metadata().map_err(failed)?;
        if metadata.mode() & 0o077 != 0 {
            return Err(unusable(format!(
                "{} has mode {:03o}, and only its owner may have access",
                path.display(),
                metadata.mode() & 0o777
            )));
        }
        let mut text = Zeroizing::new(String::new());
        file.read_to_string(&mut text).map_err(failed)?;
        SealedKeys::from_json(&text)
    }
}

/// What the publisher of a sealed site keeps beside its keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedSite {
    generation: Generation,
    epoch: u64,
    rotate: bool,
    readers: BTreeMap<NodeId, u64>,
}

impl SealedSite {
    fn new(generation: Generation, epoch: u64, rotate: bool) -> SealedSite {
        SealedSite {
            generation,
            epoch,
            rotate,
            readers: BTreeMap::new(),
        }
    }

    /// The generation the next version is sealed under.
    pub fn generation(&self) -> &Generation {
        &self.generation
    }

    /// The epoch of the version that was published last. Zero before the first.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Whether the next version begins a new epoch.
    pub fn is_rotation_due(&self) -> bool {
        self.rotate
    }

    /// The nodes that are given the key of the current epoch, and since when,
    /// in Unix seconds.
    pub fn readers(&self) -> impl Iterator<Item = (&NodeId, u64)> {
        self.readers.iter().map(|(node, since)| (node, *since))
    }

    /// Whether a node is one of the readers.
    pub fn is_reader(&self, node: &NodeId) -> bool {
        self.readers.contains_key(node)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReaderEntry {
    node: NodeId,
    since: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SiteEntry {
    site: SiteId,
    #[serde(rename = "gen")]
    generation: Generation,
    epoch: u64,
    rotate: bool,
    readers: Vec<ReaderEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SitesFile {
    schema_version: u32,
    kind: String,
    sites: Vec<SiteEntry>,
}

/// The sealed sites this node publishes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SealedSites {
    sites: BTreeMap<SiteId, SealedSite>,
}

impl SealedSites {
    /// What is kept of a sealed site that is published here. `None` for every
    /// other site.
    pub fn get(&self, site: &SiteId) -> Option<&SealedSite> {
        self.sites.get(site)
    }

    /// Every sealed site that is published here.
    pub fn iter(&self) -> impl Iterator<Item = (&SiteId, &SealedSite)> {
        self.sites.iter()
    }

    /// The epoch and the key for the version after `newest`. `None` if a new
    /// key has to be made first ([`crate::SealedCommand::Prepare`]).
    ///
    /// A key that was made for a version that was never published is used for
    /// the next one: nobody has been given it.
    pub fn publishing_key<'a>(
        &self,
        site: &SiteId,
        keys: &'a SealedKeys,
        newest: Option<&SiteRecord>,
    ) -> Option<(u64, &'a ReadKey)> {
        let entry = self.sites.get(site)?;
        let recorded = newest.and_then(|record| record.sealed.as_ref());
        let recorded = recorded.map_or(0, |sealed| sealed.epoch);
        let current = entry.epoch.max(recorded);
        let (epoch, key) = keys.newest(site)?;
        if epoch < current || (entry.rotate && epoch == current) {
            return None;
        }
        // One key for each epoch, or no node would take the next record.
        let fits = epoch > recorded || newest.is_some_and(|r| check_read_key(r, key).is_ok());
        fits.then_some((epoch, key))
    }

    /// Notes a new sealed site.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SealHistoryInvalid`] if there is one already, or a
    /// version was published.
    pub(crate) fn create(
        &mut self,
        site: SiteId,
        generation: Generation,
        newest: Option<&SiteRecord>,
    ) -> Result<(), NetworkError> {
        if newest.is_some() || self.sites.contains_key(&site) {
            return Err(NetworkError::new(
                NetworkCode::SealHistoryInvalid,
                format!("{site} is there already; a site is sealed from the beginning or never"),
            ));
        }
        self.sites
            .insert(site, SealedSite::new(generation, 0, false));
        Ok(())
    }

    /// Makes sure that the next version of a site can be sealed and signed: that
    /// there is an entry for it, and a key for its epoch. Returns whether the
    /// keys and whether the entry changed. The keys have to be written first.
    ///
    /// If the entry was lost, the next version is a re-seal without readers.
    ///
    /// # Errors
    ///
    /// * [`NetworkCode::SiteUnknown`] if the site is not one that is sealed.
    /// * [`NetworkCode::SealHistoryInvalid`] if its newest version is open.
    /// * [`NetworkCode::SealKeyFileUnusable`] if there is no room for a key.
    pub(crate) fn prepare(
        &mut self,
        site: SiteId,
        keys: &mut SealedKeys,
        newest: Option<&SiteRecord>,
        (key, generation): (&ReadKey, Generation),
        now: u64,
    ) -> Result<(bool, bool), NetworkError> {
        let recorded = match newest.map(|record| &record.sealed) {
            Some(Some(sealed)) => sealed.epoch,
            Some(None) => {
                return Err(NetworkError::new(
                    NetworkCode::SealHistoryInvalid,
                    format!("{site} is an open site"),
                ));
            }
            None if self.sites.contains_key(&site) => 0,
            None => return Err(not_sealed(&site)),
        };
        let is_lost = !self.sites.contains_key(&site);
        let entry = self
            .sites
            .entry(site)
            .or_insert_with(|| SealedSite::new(generation, recorded, true));
        let highest = keys.newest(&site).map_or(0, |(epoch, _)| epoch);
        let next = entry.epoch.max(recorded).max(highest).saturating_add(1);
        let is_due = self.publishing_key(&site, keys, newest).is_none();
        if is_due {
            keys.prepare(site, next, key, now)?;
        }
        Ok((is_due, is_lost))
    }

    /// A version was published. Returns whether it began a new epoch.
    pub(crate) fn published(&mut self, site: &SiteId, epoch: u64) -> bool {
        let Some(entry) = self.sites.get_mut(site) else {
            return false;
        };
        if epoch <= entry.epoch {
            return false;
        }
        entry.epoch = epoch;
        entry.rotate = false;
        true
    }

    /// Adds a reader. Returns whether it is new.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SiteUnknown`], and [`NetworkCode::PeerLimit`] above
    /// [`MAX_READERS`].
    pub(crate) fn share(
        &mut self,
        site: &SiteId,
        node: NodeId,
        now: u64,
    ) -> Result<bool, NetworkError> {
        let entry = self.entry(site)?;
        if entry.readers.contains_key(&node) {
            return Ok(false);
        }
        if entry.readers.len() >= MAX_READERS {
            return Err(NetworkError::new(
                NetworkCode::PeerLimit,
                format!("{site} has {MAX_READERS} readers"),
            ));
        }
        entry.readers.insert(node, now);
        Ok(true)
    }

    /// Takes a reader away, and makes a new epoch due.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SiteUnknown`], and [`NetworkCode::PeerUnknown`] if the
    /// node is no reader.
    pub(crate) fn unshare(&mut self, site: &SiteId, node: &NodeId) -> Result<(), NetworkError> {
        let entry = self.entry(site)?;
        if entry.readers.remove(node).is_none() {
            return Err(NetworkError::new(
                NetworkCode::PeerUnknown,
                format!("node {node} is no reader of {site}"),
            ));
        }
        entry.rotate = true;
        Ok(())
    }

    /// Makes a new epoch due, and with a generation also a re-seal.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SiteUnknown`].
    pub(crate) fn rotate(
        &mut self,
        site: &SiteId,
        generation: Option<Generation>,
    ) -> Result<(), NetworkError> {
        let entry = self.entry(site)?;
        entry.rotate = true;
        if let Some(generation) = generation {
            entry.generation = generation;
        }
        Ok(())
    }

    /// A node has lost what entitled it. `every` says whether it was given the
    /// keys of every site. It is removed from the readers if `revoked`. Returns
    /// the sites whose next version begins a new epoch because of that.
    pub(crate) fn node_lost(&mut self, node: &NodeId, every: bool, revoked: bool) -> Vec<SiteId> {
        let mut due: Vec<SiteId> = Vec::new();
        for (site, entry) in &mut self.sites {
            let was_reader = revoked && entry.readers.remove(node).is_some();
            if every || was_reader {
                entry.rotate = true;
                due.push(*site);
            }
        }
        due
    }

    fn entry(&mut self, site: &SiteId) -> Result<&mut SealedSite, NetworkError> {
        self.sites.get_mut(site).ok_or_else(|| not_sealed(site))
    }

    /// The JSON document of the sites.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no sites cause.
    pub fn to_json(&self) -> Result<String, NetworkError> {
        to_document(&SitesFile {
            schema_version: SCHEMA_VERSION,
            kind: SEALED_SITES_KIND.to_owned(),
            sites: self
                .sites
                .iter()
                .map(|(site, entry)| SiteEntry {
                    site: *site,
                    generation: entry.generation.clone(),
                    epoch: entry.epoch,
                    rotate: entry.rotate,
                    readers: entry
                        .readers
                        .iter()
                        .map(|(node, since)| ReaderEntry {
                            node: *node,
                            since: *since,
                        })
                        .collect(),
                })
                .collect(),
        })
    }

    /// Reads the document of [`SealedSites::to_json`].
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`].
    pub fn from_json(text: &str) -> Result<SealedSites, NetworkError> {
        let file: SitesFile = from_document(text)?;
        check_header(file.schema_version, &file.kind, SEALED_SITES_KIND)?;
        let mut sites = SealedSites::default();
        for entry in file.sites {
            if entry.readers.len() > MAX_READERS {
                return Err(invalid("a sealed site has too many readers"));
            }
            let mut site = SealedSite::new(entry.generation, entry.epoch, entry.rotate);
            for reader in entry.readers {
                if site.readers.insert(reader.node, reader.since).is_some() {
                    return Err(invalid("a sealed site has a reader twice"));
                }
            }
            if sites.sites.insert(entry.site, site).is_some() {
                return Err(invalid("a sealed site is there twice"));
            }
        }
        Ok(sites)
    }
}

fn not_sealed(site: &SiteId) -> NetworkError {
    NetworkError::new(
        NetworkCode::SiteUnknown,
        format!("{site} is not a sealed site of this computer"),
    )
}

/// What every read key as a text begins with.
const PRINTED_PREFIX: &str = "tur-read:";

const PRINTED_CONTEXT: &[u8] = b"tur-network/seal/1/read-text\0";

/// The first byte of the text form.
const PRINTED_VERSION: u8 = 0x01;

/// A read key with what it is for, to be printed and typed in.
///
/// Whoever reads the text can read the site as it is now. It is of no use after
/// the epoch has changed. The debug form does not show the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintedKey {
    /// The site.
    pub site: SiteId,
    /// The epoch the key is for.
    pub epoch: u64,
    /// The key.
    pub key: ReadKey,
}

impl PrintedKey {
    /// The text: `tur-read:` and 120 characters. It is not the `Display` form,
    /// so that it does not get into a log by accident.
    pub fn to_text(&self) -> Zeroizing<String> {
        let mut bytes: Zeroizing<Vec<u8>> = Zeroizing::new(Vec::with_capacity(75));
        bytes.push(PRINTED_VERSION);
        bytes.extend_from_slice(self.site.as_bytes());
        bytes.extend_from_slice(&self.epoch.to_be_bytes());
        bytes.extend_from_slice(self.key.as_bytes());
        let check = sha_256(&[PRINTED_CONTEXT, &bytes]);
        bytes.extend_from_slice(&check[..2]);
        let digits = Zeroizing::new(base32_encode(&bytes));
        Zeroizing::new(format!("{PRINTED_PREFIX}{}", digits.as_str()))
    }
}

impl FromStr for PrintedKey {
    type Err = NetworkError;

    fn from_str(text: &str) -> Result<PrintedKey, NetworkError> {
        let mistyped = || {
            NetworkError::new(
                NetworkCode::SealKeyWrong,
                "the text is not a printed read key, or has a typing error",
            )
        };
        let digits = text.strip_prefix(PRINTED_PREFIX).ok_or_else(mistyped)?;
        let bytes = Zeroizing::new(base32_decode(digits).ok_or_else(mistyped)?);
        let bytes: &[u8; 75] = bytes.as_slice().try_into().map_err(|_| mistyped())?;
        let (body, check) = bytes.split_at(73);
        let hash = sha_256(&[PRINTED_CONTEXT, body]);
        if *check != hash[..2] || body[0] != PRINTED_VERSION {
            return Err(mistyped());
        }
        let mut site = [0u8; 32];
        site.copy_from_slice(&body[1..33]);
        let mut epoch = [0u8; 8];
        epoch.copy_from_slice(&body[33..41]);
        let mut key = Zeroizing::new([0u8; 32]);
        key.copy_from_slice(&body[41..]);
        Ok(PrintedKey {
            site: SiteId::from_bytes(site),
            epoch: u64::from_be_bytes(epoch),
            key: ReadKey::from_bytes(*key),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::blobstore::MemoryStore;
    use crate::encoding::hex_encode;
    use crate::envelope::Envelope;
    use crate::files::write_atomic;
    use crate::seal::SealRandom;
    use crate::sealed::{SealedBuilder, sign_sealed_version};
    use crate::site::SiteBook;
    use crate::testing::{Scratch, sealed_secret, secret, site_secret};

    const NOW: u64 = 1_800_000_000;

    fn node(number: u8) -> NodeId {
        secret(number).node_id()
    }

    fn site() -> SiteId {
        site_secret(1).site_id()
    }

    fn code<T>(result: Result<T, NetworkError>) -> NetworkCode {
        match result {
            Ok(_) => panic!("it was accepted"),
            Err(error) => error.code,
        }
    }

    /// The publisher of site 1, without a node.
    #[derive(Clone)]
    struct Publisher {
        store: MemoryStore,
        sites: SealedSites,
        keys: SealedKeys,
        book: SiteBook,
    }

    impl Publisher {
        fn new() -> Publisher {
            let mut sites = SealedSites::default();
            let generation = Generation::from_bytes([1; 16]);
            sites.create(site(), generation, None).expect("created");
            Publisher {
                store: MemoryStore::new(),
                sites,
                keys: SealedKeys::default(),
                book: SiteBook::default(),
            }
        }

        fn newest(&self) -> Option<SiteRecord> {
            self.book.newest(&site()).map(|(record, _)| record.clone())
        }

        fn prepare(&mut self, random: u8) -> Result<(bool, bool), NetworkError> {
            let random = SealRandom::from_bytes([random; 48]);
            let newest = self.newest();
            let key = random.read_key();
            let fresh = (&key, random.generation());
            let keys = &mut self.keys;
            self.sites
                .prepare(site(), keys, newest.as_ref(), fresh, NOW)
        }

        /// Signs a version without taking it into the book.
        fn sign(&mut self) -> Result<SiteRecord, NetworkError> {
            self.signed().map(|(record, _)| record)
        }

        fn signed(&mut self) -> Result<(SiteRecord, Envelope), NetworkError> {
            let generation = match self.sites.get(&site()) {
                Some(entry) => entry.generation().clone(),
                None => Generation::from_bytes([9; 16]),
            };
            let mut builder = SealedBuilder::new(&sealed_secret(1), &generation);
            builder.add_bytes(&mut self.store, "a", b"text")?;
            let content = builder.finish(&mut self.store)?;
            let previous = self.book.newest(&site()).map(|(_, envelope)| envelope);
            let (envelope, record) = sign_sealed_version(
                &mut self.store,
                &sealed_secret(1),
                &self.sites,
                &self.keys,
                previous,
                &content,
                "",
                NOW,
            )?;
            Ok((record, envelope))
        }

        fn publish(&mut self) -> Result<SiteRecord, NetworkError> {
            let (record, envelope) = self.signed()?;
            self.book.insert(&envelope, NOW)?;
            let epoch = record.sealed.as_ref().map_or(0, |sealed| sealed.epoch);
            self.sites.published(&site(), epoch);
            Ok(record)
        }

        /// Stops and starts again from what was written.
        fn restart(&mut self) {
            let keys = self.keys.to_json().expect("written");
            self.keys = SealedKeys::from_json(&keys).expect("read");
            let sites = self.sites.to_json().expect("written");
            self.sites = SealedSites::from_json(&sites).expect("read");
        }
    }

    fn epoch(record: &SiteRecord) -> u64 {
        record.sealed.as_ref().expect("a sealed record").epoch
    }

    #[test]
    fn a_crash_between_storing_the_key_and_signing_loses_nothing() {
        let mut publisher = Publisher::new();
        // Without a key nothing is signed.
        assert_eq!(code(publisher.sign()), NetworkCode::SealKeyMissing);
        assert_eq!(publisher.prepare(1), Ok((true, false)));
        // It stops, before or after signing, and nothing was published.
        publisher.sign().expect("signed");
        publisher.restart();
        // The next attempt uses the key that is there, not the new one.
        assert_eq!(publisher.prepare(2), Ok((false, false)));
        let record = publisher.publish().expect("published");
        assert_eq!(epoch(&record), 1);
        let expected = SealRandom::from_bytes([1; 48]).read_key();
        assert_eq!(publisher.keys.for_record(&record), Some(&expected));
        // The same while a rotation is due.
        publisher.sites.rotate(&site(), None).expect("due");
        assert_eq!(code(publisher.sign()), NetworkCode::SealKeyMissing);
        assert_eq!(publisher.prepare(3), Ok((true, false)));
        publisher.restart();
        assert_eq!(publisher.prepare(4), Ok((false, false)));
        let record = publisher.publish().expect("published");
        assert_eq!((record.seq, epoch(&record)), (2, 2));
        let entry = publisher.sites.get(&site()).expect("an entry");
        assert_eq!((entry.epoch(), entry.is_rotation_due()), (2, false));
        // And without one, the epoch stays.
        assert_eq!(publisher.prepare(5), Ok((false, false)));
        assert_eq!(epoch(&publisher.publish().expect("published")), 2);
    }

    #[test]
    fn what_is_lost_is_replaced_by_a_new_epoch() {
        let mut publisher = Publisher::new();
        publisher.prepare(1).expect("prepared");
        publisher.publish().expect("published");
        // The keys.
        let mut other = publisher.clone();
        other.keys = SealedKeys::default();
        assert_eq!(other.prepare(2), Ok((true, false)));
        assert_eq!(epoch(&other.publish().expect("published")), 2);
        // The entry: another generation, a new epoch and no readers.
        let mut other = publisher.clone();
        other.sites.share(&site(), node(2), NOW).expect("a reader");
        other.sites = SealedSites::default();
        assert_eq!(code(other.sign()), NetworkCode::SealKeyMissing);
        assert_eq!(other.prepare(2), Ok((true, true)));
        let entry = other.sites.get(&site()).expect("an entry").clone();
        assert_eq!(entry.readers().count(), 0);
        assert_eq!(*entry.generation(), Generation::from_bytes([2; 16]));
        assert_eq!(epoch(&other.publish().expect("published")), 2);
        // Older files that were put back: no key and no epoch is used twice.
        let mut older = publisher.clone();
        publisher.sites.rotate(&site(), None).expect("due");
        publisher.prepare(3).expect("prepared");
        publisher.publish().expect("published");
        older.book = publisher.book.clone();
        assert_eq!(older.prepare(4), Ok((true, false)));
        assert_eq!(epoch(&older.publish().expect("published")), 3);
    }

    #[test]
    fn a_site_is_sealed_from_the_beginning_or_never() {
        let mut publisher = Publisher::new();
        let generation = Generation::from_bytes([1; 16]);
        let again = publisher.sites.create(site(), generation.clone(), None);
        assert_eq!(code(again), NetworkCode::SealHistoryInvalid);
        let open = crate::site::publish(
            &mut publisher.store,
            &site_secret(2),
            None,
            Vec::new(),
            "",
            NOW,
        );
        let (_, record) = open.expect("published");
        let mut sites = SealedSites::default();
        let result = sites.create(record.site, generation.clone(), Some(&record));
        assert_eq!(code(result), NetworkCode::SealHistoryInvalid);
        let key = ReadKey::from_bytes([1; 32]);
        let mut keys = SealedKeys::default();
        let fresh = (&key, generation.clone());
        let result = sites.prepare(record.site, &mut keys, Some(&record), fresh, NOW);
        assert_eq!(code(result), NetworkCode::SealHistoryInvalid);
        let fresh = (&key, generation);
        let result = sites.prepare(record.site, &mut keys, None, fresh, NOW);
        assert_eq!(code(result), NetworkCode::SiteUnknown);
        assert_eq!(sites, SealedSites::default());
        assert_eq!(keys, SealedKeys::default());
    }

    #[test]
    fn files_sealed_before_a_reseal_are_not_signed_after_it() {
        let mut publisher = Publisher::new();
        publisher.prepare(1).expect("prepared");
        let mut builder = SealedBuilder::new(&sealed_secret(1), &Generation::from_bytes([1; 16]));
        builder
            .add_bytes(&mut publisher.store, "a", b"text")
            .expect("added");
        let content = builder.finish(&mut publisher.store).expect("finished");
        let next = Generation::from_bytes([7; 16]);
        publisher.sites.rotate(&site(), Some(next)).expect("due");
        publisher.prepare(2).expect("prepared");
        let result = sign_sealed_version(
            &mut publisher.store,
            &sealed_secret(1),
            &publisher.sites,
            &publisher.keys,
            None,
            &content,
            "",
            NOW,
        );
        assert_eq!(code(result), NetworkCode::SealFormInvalid);
    }

    #[test]
    fn readers_come_and_go() {
        let mut sites = Publisher::new().sites;
        assert_eq!(sites.share(&site(), node(2), NOW), Ok(true));
        assert_eq!(sites.share(&site(), node(2), NOW + 1), Ok(false));
        let entry = sites.get(&site()).expect("an entry");
        assert_eq!(entry.readers().collect::<Vec<_>>(), [(&node(2), NOW)]);
        assert!(entry.is_reader(&node(2)) && !entry.is_reader(&node(3)));
        assert!(!entry.is_rotation_due());
        let result = sites.unshare(&site(), &node(3));
        assert_eq!(code(result), NetworkCode::PeerUnknown);
        assert_eq!(sites.unshare(&site(), &node(2)), Ok(()));
        let entry = sites.get(&site()).expect("an entry");
        assert!(!entry.is_reader(&node(2)) && entry.is_rotation_due());

        // A node that is not trusted any more is no reader either.
        let mut sites = Publisher::new().sites;
        sites.share(&site(), node(2), NOW).expect("a reader");
        assert_eq!(sites.node_lost(&node(3), false, true), Vec::new());
        assert_eq!(sites.node_lost(&node(2), false, false), Vec::new());
        assert_eq!(sites.node_lost(&node(2), false, true), vec![site()]);
        assert_eq!(sites.node_lost(&node(3), true, true), vec![site()]);

        let unknown = site_secret(2).site_id();
        let result = sites.share(&unknown, node(2), NOW);
        assert_eq!(code(result), NetworkCode::SiteUnknown);
        for number in 0..MAX_READERS {
            let mut bytes = [0u8; 32];
            bytes[..8].copy_from_slice(&(number as u64).to_be_bytes());
            let added = sites.share(&site(), NodeId::from_bytes(bytes), NOW);
            assert_eq!(added, Ok(true));
        }
        let result = sites.share(&site(), node(2), NOW);
        assert_eq!(code(result), NetworkCode::PeerLimit);
    }

    #[test]
    fn a_key_is_taken_only_if_it_fits_and_there_is_room() {
        let mut publisher = Publisher::new();
        publisher.prepare(1).expect("prepared");
        let record = publisher.publish().expect("published");
        let key = SealRandom::from_bytes([1; 48]).read_key();
        let mut keys = SealedKeys::default();
        let wrong = ReadKey::from_bytes([2; 32]);
        let result = keys.take(&record, &wrong, None, NOW);
        assert_eq!(code(result), NetworkCode::SealKeyWrong);
        assert_eq!(keys, SealedKeys::default());
        assert_eq!(keys.take(&record, &key, Some(node(2)), NOW), Ok(true));
        assert_eq!(keys.take(&record, &key, None, NOW + 1), Ok(false));
        assert_eq!(keys.giver(&site(), 1), Some(node(2)));
        // A publisher that signed two keys for one epoch.
        let mut second = record.clone();
        let part = second.sealed.as_mut().expect("a sealed record");
        part.commit = hex_encode(&wrong.commitment(&site(), 1));
        let before = keys.clone();
        let result = keys.take(&second, &wrong, None, NOW + 2);
        assert_eq!(code(result), NetworkCode::SealHistoryInvalid);
        assert_eq!(keys, before);
        assert_eq!(keys.epochs().collect::<Vec<_>>(), [(site(), 1)]);
        assert!(keys.drop_where(|other, epoch| *other == site() && epoch == 1));
        assert!(!keys.drop_where(|_, _| true));

        for epoch in 1..=MAX_READ_KEYS as u64 {
            let other = site_secret(2).site_id();
            keys.prepare(other, epoch, &key, NOW).expect("room");
        }
        let result = keys.take(&record, &key, None, NOW);
        assert_eq!(code(result), NetworkCode::SealKeyFileUnusable);
    }

    #[test]
    fn the_key_file_is_refused_when_others_can_read_it() {
        let scratch = Scratch::new("sealed-keys");
        let path = scratch.path().join("sealed-keys.json");
        assert_eq!(SealedKeys::load(&path), Ok(SealedKeys::default()));
        let mut publisher = Publisher::new();
        publisher.prepare(0xab).expect("prepared");
        let text = publisher.keys.to_json().expect("written");
        write_atomic(&path, &text).expect("stored");
        assert_eq!(SealedKeys::load(&path), Ok(publisher.keys.clone()));
        for mode in [0o640, 0o604, 0o620, 0o610, 0o601] {
            fs::set_permissions(&path, Permissions::from_mode(mode)).expect("mode set");
            let error = SealedKeys::load(&path).expect_err("refused");
            assert_eq!(error.code, NetworkCode::SealKeyFileUnusable, "{mode:o}");
        }
        // No content of it gets into an error or a debug form.
        fs::set_permissions(&path, Permissions::from_mode(0o600)).expect("mode set");
        let digits = "ab".repeat(32);
        assert!(text.contains(&digits));
        assert!(!format!("{:?}", publisher.keys).contains("abab"));
        for wrong in [
            text.replace("\"at\"", "\"when\""),
            text.replace("\"epoch\": 1", "\"epoch\": 0"),
            text.replace(&digits, &digits.to_uppercase()),
            text.replace(&digits, &digits[1..]),
            text.replace(SEALED_KEYS_KIND, SEALED_SITES_KIND),
            text.replace("]", ""),
        ] {
            assert_ne!(wrong, text);
            write_atomic(&path, &wrong).expect("stored");
            let error = SealedKeys::load(&path).expect_err("refused");
            assert_eq!(error.code, NetworkCode::SealKeyFileUnusable);
            assert!(!error.to_string().contains("abab"), "{error}");
        }
    }

    #[test]
    fn the_documents_have_the_form_that_is_written_down() {
        let mut publisher = Publisher::new();
        publisher.prepare(1).expect("prepared");
        publisher
            .sites
            .share(&site(), node(2), NOW)
            .expect("a reader");
        let parsed = |text: Result<String, NetworkError>| {
            serde_json::from_str::<serde_json::Value>(&text.expect("written")).expect("JSON")
        };
        let keys = parsed(publisher.keys.to_json());
        let expected = serde_json::json!({
            "schema_version": 1,
            "kind": "tur-network-sealed-keys",
            "keys": [{
                "site": site().to_string(),
                "epoch": 1,
                "key": "01".repeat(32),
                "from": null,
                "at": NOW
            }]
        });
        assert_eq!(keys, expected);
        let sites = parsed(publisher.sites.to_json());
        let expected = serde_json::json!({
            "schema_version": 1,
            "kind": "tur-network-sealed-sites",
            "sites": [{
                "site": site().to_string(),
                "gen": "01".repeat(16),
                "epoch": 0,
                "rotate": false,
                "readers": [{"node": node(2).to_string(), "since": NOW}]
            }]
        });
        assert_eq!(sites, expected);
    }

    #[test]
    fn a_printed_key_is_a_text_with_a_check() {
        let vectors = include_str!("../tests/vectors/sealing.json");
        let vectors: serde_json::Value = serde_json::from_str(vectors).expect("JSON");
        let text = vectors["read_text"].as_str().expect("a text");
        assert_eq!(text.len(), PRINTED_PREFIX.len() + 120);
        let printed = text.parse::<PrintedKey>().expect("read");
        assert_eq!(printed.site.to_string(), vectors["site"]);
        assert_eq!(printed.epoch, 2);
        assert_eq!(printed.to_text().as_str(), text);
        let key = serde_json::to_value(&printed.key).expect("JSON");
        assert_eq!(key, vectors["version"]["read_key"]);
        assert!(!format!("{printed:?}").contains("4041"));

        // One character changed anywhere, or two that change places.
        let characters: Vec<char> = text.chars().collect();
        for position in 0..characters.len() {
            let mut wrong = characters.clone();
            wrong[position] = if wrong[position] == 'q' { 'r' } else { 'q' };
            let wrong: String = wrong.into_iter().collect();
            let result = wrong.parse::<PrintedKey>();
            assert_eq!(code(result), NetworkCode::SealKeyWrong, "{position}");
        }
        let upper = text.to_uppercase();
        for wrong in ["", "tur-read:", &text[9..], &text[..128], &upper] {
            assert!(wrong.parse::<PrintedKey>().is_err());
        }
    }
}
