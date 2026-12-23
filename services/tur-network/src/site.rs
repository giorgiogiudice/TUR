// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Sites: static content that a key vouches for.
//!
//! A site is an Ed25519 key pair of its own, apart from the key of the node
//! that publishes it. Its public key, [`SiteId`], is its name for ever; the
//! secret key, [`SiteSecret`], signs its versions. Publishing on another
//! computer means moving that key there, and the node key never goes along.
//!
//! Each version is a signed [`SiteRecord`] that names a tree of files
//! ([`crate::content::TreeManifest`]) and the record before it. So the records
//! are a chain: whoever holds some of them can check that none was changed or
//! left out, with nothing but the identifier of the site.
//!
//! A [`SiteWithdrawal`] asks everybody who holds versions of the site to stop.
//! It is a request that honest nodes follow, and nothing more: nobody can make
//! another computer delete what it has copied.
//!
//! # Sealed sites
//!
//! The record of a site that only its readers can read has a [`SealedPart`],
//! and its root is that of [`crate::sealed`]. A site is sealed from its first
//! version or never, and every check of a chain here enforces that. Before its
//! first version there is no chain. So the secret key says it too, in its file
//! and wherever that is copied to, and [`sign_version`] refuses such a key.
//!
//! # Names
//!
//! A site identifier is not readable. A person can give a site a **petname**
//! ([`SiteBook::set_name`]), which is a nickname on this computer only and is
//! never sent anywhere. A readable name that means the same site to everybody
//! needs somebody who decides who gets it: a registry, or something else that
//! the whole world agrees on. That is outside this component, and no name here
//! pretends to be one.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::SCHEMA_VERSION;
use crate::blobstore::BlobStore;
use crate::codes::{NetworkCode, NetworkError};
use crate::content::{
    CHUNK_SIZE, ContentId, FileManifest, MAX_FILE_CHUNKS, MAX_FILE_SIZE, TreeEntry, TreeManifest,
    media_type_for, validate_path,
};
use crate::encoding::hex_decode_array;
use crate::envelope::Envelope;
use crate::files::{check_header, from_document, to_document};
use crate::keys::{KeyKind, PublicKey, SigningKey, load_key, write_new_key};
use crate::record::MAX_CLOCK_LEAD;

/// The directory of the site keys in the state directory.
pub const SITE_KEY_DIRECTORY: &str = "sites";

/// The `kind` of the key file of a site.
pub const SITE_KEY_KIND: &str = "tur-network-site-key";

/// The `kind` of the file that holds the site book.
pub const SITES_KIND: &str = "tur-network-sites";

/// The version of the construction of sealed sites.
pub const SEALED_VERSION: u32 = 1;

/// The longest title, in characters.
pub const MAX_TITLE: usize = 80;

/// The longest petname, in characters.
pub const MAX_NAME: usize = 63;

/// The most records kept of one site. The oldest are forgotten first.
pub const MAX_HISTORY: usize = 256;

const SITE_KEY: KeyKind = KeyKind {
    kind: SITE_KEY_KIND,
    missing: NetworkCode::SiteKeyMissing,
    exists: NetworkCode::SiteKeyExists,
    permissions: NetworkCode::SiteKeyPermissions,
    format: NetworkCode::SiteKeyFormat,
    seed: NetworkCode::SiteKeySeed,
    can_be_sealed: true,
};

/// The identifier of a site: its Ed25519 public key.
///
/// Its text form is the letter `s` and 52 characters of lowercase base32. It
/// is another type than [`crate::NodeId`], so that one is never taken for the
/// other.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SiteId([u8; 32]);

impl SiteId {
    /// The identifier with these public-key bytes.
    pub const fn from_bytes(bytes: [u8; 32]) -> SiteId {
        SiteId(bytes)
    }

    /// The public-key bytes.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for SiteId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "s{}", PublicKey::from_bytes(self.0))
    }
}

impl fmt::Debug for SiteId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SiteId({self})")
    }
}

impl FromStr for SiteId {
    type Err = NetworkError;

    fn from_str(text: &str) -> Result<SiteId, NetworkError> {
        text.strip_prefix('s')
            .and_then(PublicKey::from_text)
            .map(|key| SiteId(*key.as_bytes()))
            .ok_or_else(|| {
                NetworkError::new(
                    NetworkCode::SiteIdInvalid,
                    "a site identifier is the letter s and 52 characters of a-z and 2-7",
                )
            })
    }
}

impl Serialize for SiteId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for SiteId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<SiteId, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse::<SiteId>()
            .map_err(|_| serde::de::Error::custom("not a site identifier"))
    }
}

/// The secret key of a site. Whoever has it can publish in its name.
///
/// It cannot be cloned or serialised, and its debug form shows nothing.
pub struct SiteSecret {
    key: SigningKey,
    sealed: bool,
}

impl SiteSecret {
    /// The key pair of an open site with this seed. The seed must come from the
    /// random generator of the operating system.
    pub fn from_seed(seed: [u8; 32]) -> SiteSecret {
        SiteSecret {
            key: SigningKey::from_seed(seed),
            sealed: false,
        }
    }

    /// The key pair of a sealed site with this seed, which must come from the
    /// same place. The keys are those of [`SiteSecret::from_seed`]. The
    /// difference is that no open version is signed with them.
    pub fn of_sealed_site(seed: [u8; 32]) -> SiteSecret {
        SiteSecret {
            key: SigningKey::from_seed(seed),
            sealed: true,
        }
    }

    /// Whether the key was made for a sealed site.
    pub fn is_sealed(&self) -> bool {
        self.sealed
    }

    /// The identifier of the site with this key.
    pub fn site_id(&self) -> SiteId {
        SiteId(*self.key.public().as_bytes())
    }

    pub(crate) fn key(&self) -> &SigningKey {
        &self.key
    }
}

impl fmt::Debug for SiteSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SiteSecret(..)")
    }
}

/// The file for the key of a site: `sites/<site>.key` in the state directory.
pub fn site_key_path(directory: &Path, site: &SiteId) -> PathBuf {
    directory
        .join(SITE_KEY_DIRECTORY)
        .join(format!("{site}.key"))
}

/// Where the program that publishes a sealed site notes, beside the key of the
/// site, that it is sealed: `sites/<site>.sealed.json` in the state directory.
///
/// The core does not write this file and does not read what is in it. Its
/// command line publishes no site that has one: before the first version of a
/// site nothing else may be left that says the site is sealed (design, 7.1).
pub fn sealed_mark_path(directory: &Path, site: &SiteId) -> PathBuf {
    site_key_path(directory, site).with_extension("sealed.json")
}

/// Writes the key to a new file that only its owner can open. The file of a
/// sealed site says that it is one.
///
/// # Errors
///
/// [`NetworkCode::SiteKeyExists`] if there is a file already: a key is never
/// replaced. [`NetworkCode::StateUnwritable`] if it cannot be written.
pub fn write_new_site_key(path: &Path, secret: &SiteSecret) -> Result<(), NetworkError> {
    write_new_key(path, &secret.key, secret.sealed, &SITE_KEY)
}

/// Reads the key of a site from a file.
///
/// # Errors
///
/// [`NetworkCode::SiteKeyMissing`], [`NetworkCode::StateUnreadable`],
/// [`NetworkCode::SiteKeyPermissions`] if its group or other users have
/// access, [`NetworkCode::SiteKeyFormat`] and [`NetworkCode::SiteKeySeed`].
pub fn load_site_key(path: &Path) -> Result<SiteSecret, NetworkError> {
    let (key, sealed) = load_key(path, &SITE_KEY)?;
    Ok(SiteSecret { key, sealed })
}

/// The usable part of a title: without control characters and cut to
/// [`MAX_TITLE`] characters.
pub fn clean_title(title: &str) -> String {
    title
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_TITLE)
        .collect()
}

fn invalid(detail: &str) -> NetworkError {
    NetworkError::new(NetworkCode::SiteRecordInvalid, detail)
}

fn check_time(at: u64, now: u64) -> Result<(), NetworkError> {
    if at > now.saturating_add(MAX_CLOCK_LEAD) {
        return Err(NetworkError::new(
            NetworkCode::SiteRecordFuture,
            format!("dated {at}, and it is {now}"),
        ));
    }
    Ok(())
}

/// What the record of a sealed site says beside the usual.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealedPart {
    /// The version of the construction, [`SEALED_VERSION`].
    pub v: u32,
    /// Which read key the version is for, from 1. It never goes back.
    pub epoch: u64,
    /// What that key must give ([`crate::seal::ReadKey::commitment`]), as 64
    /// hexadecimal digits.
    pub commit: String,
}

impl SealedPart {
    fn is_usable(&self) -> bool {
        self.v == SEALED_VERSION
            && self.epoch >= 1
            && hex_decode_array::<32>(&self.commit).is_some()
    }
}

/// A property that is there has a value. Without this, `null` would be a second
/// way to write that it is not there.
fn not_null<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// One version of a site. Signed by the site itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteRecord {
    /// The site.
    pub site: SiteId,
    /// The number of the version, from 1. A record replaces another only if
    /// its number is higher.
    pub seq: u64,
    /// When it was published, in Unix seconds, by the publisher's clock.
    pub published_at: u64,
    /// The tree manifest of the version, or the [`crate::sealed::SealedRoot`]
    /// if the site is sealed.
    pub root: ContentId,
    /// A title for people: at most [`MAX_TITLE`] characters, none of them a
    /// control character. Empty for a sealed site, whose title is sealed too.
    pub title: String,
    /// The [`Envelope::id`] of the record before this one. None for the first.
    pub previous: Option<ContentId>,
    /// There for a sealed site only. The record of an open site has exactly the
    /// bytes it would have if there were no sealed ones.
    #[serde(
        default,
        deserialize_with = "not_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub sealed: Option<SealedPart>,
}

impl SiteRecord {
    /// The kind of envelope it travels in.
    pub const KIND: &'static str = "site-record";

    /// Verifies an envelope and the record in it. `now` is in Unix seconds.
    ///
    /// # Errors
    ///
    /// Those of [`Envelope::open`]; [`NetworkCode::SiteRecordInvalid`] if
    /// another key signed it, the number is zero, the title is not usable, or
    /// a first record names one before it or a later one does not;
    /// [`NetworkCode::SealFormInvalid`] if its sealed part is not usable or it
    /// has a title as well; [`NetworkCode::SiteRecordFuture`].
    pub fn open(envelope: &Envelope, now: u64) -> Result<SiteRecord, NetworkError> {
        let (signer, record) = envelope.open_site::<SiteRecord>(SiteRecord::KIND)?;
        if signer != record.site {
            return Err(invalid("the record was not signed by its site"));
        }
        if record.seq == 0 {
            return Err(invalid("the first version has the number 1"));
        }
        if (record.seq == 1) != record.previous.is_none() {
            return Err(invalid("only the first version has none before it"));
        }
        if clean_title(&record.title) != record.title {
            return Err(invalid("the title is too long or has control characters"));
        }
        if let Some(sealed) = &record.sealed
            && !(sealed.is_usable() && record.title.is_empty())
        {
            return Err(NetworkError::new(
                NetworkCode::SealFormInvalid,
                "the sealed part of the record is not usable, or there is an open title",
            ));
        }
        check_time(record.published_at, now)?;
        Ok(record)
    }

    fn follows(&self, before: &SiteRecord, envelope: &Envelope) -> bool {
        before.seq.checked_add(1) == Some(self.seq) && self.previous == Some(envelope.id())
    }
}

/// The publisher asks everybody who holds versions of a site up to a number to
/// stop serving and keeping them. Signed by the site itself.
///
/// It is remembered, so that a withdrawn record is not taken again. Honest
/// nodes follow it. Nobody can make the others do so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteWithdrawal {
    /// The site.
    pub site: SiteId,
    /// The last number that is withdrawn. A later version can follow.
    pub seq_after: u64,
    /// When it was withdrawn, in Unix seconds.
    pub at: u64,
}

impl SiteWithdrawal {
    /// The kind of envelope it travels in.
    pub const KIND: &'static str = "site-withdrawal";

    /// Verifies an envelope and the withdrawal in it.
    ///
    /// # Errors
    ///
    /// As for [`SiteRecord::open`].
    pub fn open(envelope: &Envelope, now: u64) -> Result<SiteWithdrawal, NetworkError> {
        let (signer, withdrawal) = envelope.open_site::<SiteWithdrawal>(SiteWithdrawal::KIND)?;
        if signer != withdrawal.site {
            return Err(invalid("the withdrawal was not signed by its site"));
        }
        check_time(withdrawal.at, now)?;
        Ok(withdrawal)
    }

    /// Signs a withdrawal.
    ///
    /// # Errors
    ///
    /// None in practice; those of [`Envelope::seal`].
    pub fn sign(secret: &SiteSecret, seq_after: u64, now: u64) -> Result<Envelope, NetworkError> {
        let withdrawal = SiteWithdrawal {
            site: secret.site_id(),
            seq_after,
            at: now,
        };
        Envelope::seal_site(secret, SiteWithdrawal::KIND, &withdrawal)
    }
}

/// Checks that a later record of a site keeps to what an earlier one says about
/// sealing. There may be others between them.
///
/// # Errors
///
/// [`NetworkCode::SealHistoryInvalid`].
pub(crate) fn check_sealing(earlier: &SiteRecord, later: &SiteRecord) -> Result<(), NetworkError> {
    let fault = match (&earlier.sealed, &later.sealed) {
        (None, None) => return Ok(()),
        (None, Some(_)) => "is sealed, and an earlier one is open",
        (Some(_), None) => "is open, and an earlier one is sealed",
        (Some(before), Some(after)) if after.epoch < before.epoch => {
            "has a lower epoch than an earlier one"
        }
        (Some(before), Some(after))
            if (after.epoch == before.epoch) != (after.commit == before.commit) =>
        {
            "does not have one key for each epoch"
        }
        (Some(_), Some(_)) => return Ok(()),
    };
    Err(NetworkError::new(
        NetworkCode::SealHistoryInvalid,
        format!("version {} of {} {fault}", later.seq, later.site),
    ))
}

/// Verifies that some records, oldest first, are versions of one site that
/// follow each other without a gap, and returns them.
///
/// The first need not be the first version ever; then it names one before it
/// that is not here.
///
/// # Errors
///
/// Those of [`SiteRecord::open`]; [`NetworkCode::SiteChainBroken`] if one does
/// not continue the one before it; [`NetworkCode::SealHistoryInvalid`] if one
/// is sealed and the one before it is not, or the reverse, or an epoch goes
/// back.
pub fn verify_chain(chain: &[Envelope], now: u64) -> Result<Vec<SiteRecord>, NetworkError> {
    let mut records: Vec<SiteRecord> = Vec::with_capacity(chain.len());
    let mut before: Option<&Envelope> = None;
    for envelope in chain {
        let record = SiteRecord::open(envelope, now)?;
        if let (Some(last), Some(last_envelope)) = (records.last(), before)
            && (last.site != record.site || !record.follows(last, last_envelope))
        {
            return Err(chain_broken(&record));
        }
        if let Some(last) = records.last() {
            check_sealing(last, &record)?;
        }
        records.push(record);
        before = Some(envelope);
    }
    Ok(records)
}

fn chain_broken(record: &SiteRecord) -> NetworkError {
    NetworkError::new(
        NetworkCode::SiteChainBroken,
        format!(
            "version {} of {} does not continue the version before it",
            record.seq, record.site
        ),
    )
}

/// Checks a petname: 1 to [`MAX_NAME`] characters of `a-z`, `0-9` and `-`.
///
/// # Errors
///
/// [`NetworkCode::SiteNameInvalid`].
pub fn validate_name(name: &str) -> Result<(), NetworkError> {
    let known = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    if name.is_empty() || name.len() > MAX_NAME || !name.bytes().all(known) {
        return Err(NetworkError::new(
            NetworkCode::SiteNameInvalid,
            format!("a name has 1 to {MAX_NAME} characters of a-z, 0-9 and -"),
        ));
    }
    Ok(())
}

/// How a record compares with what is held of its site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// It is newer than every record that is held.
    Newer,
    /// It is exactly the newest record that is held.
    Newest,
    /// It is older than the newest one, and does not contradict what is held.
    Older,
}

/// What is held of one site.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Held {
    /// The records that follow each other without a gap, oldest first.
    chain: Vec<(SiteRecord, Envelope)>,
    /// The record of a sealed version that the person reads. It is needed to
    /// read it, also when the chain does not lead to it any more.
    aside: Option<(SiteRecord, Envelope)>,
    withdrawal: Option<(SiteWithdrawal, Envelope)>,
    /// The title the person gave when they created the site here.
    created: Option<String>,
}

impl Held {
    fn withdrawn_up_to(&self) -> u64 {
        self.withdrawal
            .as_ref()
            .map_or(0, |(withdrawal, _)| withdrawal.seq_after)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HeldFile {
    site: SiteId,
    chain: Vec<Envelope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aside: Option<Envelope>,
    withdrawal: Option<Envelope>,
    created: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SitesFile {
    schema_version: u32,
    kind: String,
    sites: Vec<HeldFile>,
    names: BTreeMap<String, SiteId>,
}

/// The sites this computer knows: their newest record, the records before it
/// as far as they are held, withdrawals, and petnames.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteBook {
    sites: BTreeMap<SiteId, Held>,
    names: BTreeMap<String, SiteId>,
}

impl SiteBook {
    /// Notes a site that was created here, with the title for its first
    /// version.
    pub fn created(&mut self, site: SiteId, title: &str) {
        self.sites.entry(site).or_default().created = Some(clean_title(title));
    }

    /// The title given when the site was created here. `None` if it was not.
    pub fn created_title(&self, site: &SiteId) -> Option<&str> {
        self.sites
            .get(site)
            .and_then(|held| held.created.as_deref())
    }

    /// Every site, in the order of their identifiers.
    pub fn sites(&self) -> impl Iterator<Item = SiteId> {
        self.sites.keys().copied()
    }

    /// The newest record of a site, even if it was withdrawn.
    pub fn newest(&self, site: &SiteId) -> Option<(&SiteRecord, &Envelope)> {
        self.sites
            .get(site)
            .and_then(|held| held.chain.last())
            .map(|newest| (&newest.0, &newest.1))
    }

    /// The newest record of a site, unless it was withdrawn.
    pub fn current(&self, site: &SiteId) -> Option<(&SiteRecord, &Envelope)> {
        let withdrawn = self.withdrawn_up_to(site);
        self.newest(site)
            .filter(|(record, _)| record.seq > withdrawn)
    }

    /// The record of the version with this root, if it is held.
    pub fn version(&self, site: &SiteId, root: &ContentId) -> Option<&SiteRecord> {
        let held = self.sites.get(site)?;
        let mut newest_first = held.chain.iter().rev().chain(&held.aside);
        newest_first
            .find(|(record, _)| record.root == *root)
            .map(|(record, _)| record)
    }

    /// Keeps the record of this version until [`SiteBook::release`], also if
    /// the chain is begun anew. There is one such record for each site.
    pub(crate) fn set_aside(&mut self, site: &SiteId, root: &ContentId) {
        let Some(held) = self.sites.get_mut(site) else {
            return;
        };
        let mut newest_first = held.chain.iter().rev();
        let found = newest_first.find(|(record, _)| record.root == *root);
        if let Some(found) = found.cloned() {
            held.aside = Some(found);
        }
    }

    /// Ends [`SiteBook::set_aside`].
    pub(crate) fn release(&mut self, site: &SiteId) {
        if let Some(held) = self.sites.get_mut(site) {
            held.aside = None;
        }
    }

    /// The newest record of a sealed site for this epoch, unless it was
    /// withdrawn.
    pub fn of_epoch(&self, site: &SiteId, epoch: u64) -> Option<(&SiteRecord, &Envelope)> {
        let withdrawn = self.withdrawn_up_to(site);
        let mut newest_first = self.sites.get(site)?.chain.iter().rev();
        newest_first
            .find(|(record, _)| {
                let sealed = record.sealed.as_ref();
                record.seq > withdrawn && sealed.is_some_and(|sealed| sealed.epoch == epoch)
            })
            .map(|(record, envelope)| (record, envelope))
    }

    /// The records that are held of a site, oldest first. Each continues the
    /// one before it.
    pub fn history(&self, site: &SiteId) -> Vec<Envelope> {
        self.sites
            .get(site)
            .map(|held| {
                held.chain
                    .iter()
                    .map(|(_, envelope)| envelope.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The last number that was withdrawn; zero if none was.
    pub fn withdrawn_up_to(&self, site: &SiteId) -> u64 {
        self.sites.get(site).map_or(0, Held::withdrawn_up_to)
    }

    /// Whether this version of a site is one that was withdrawn. `root` is its
    /// tree manifest.
    ///
    /// A version that is too old to be in the history here counts as withdrawn
    /// if anything of the site was. Content that was published again under a
    /// later number does not, for as long as that number stands.
    pub fn is_withdrawn(&self, site: &SiteId, root: &ContentId) -> bool {
        let withdrawn = self.withdrawn_up_to(site);
        if withdrawn == 0 {
            return false;
        }
        let version = self.version(site, root);
        version.is_none_or(|record| record.seq <= withdrawn)
    }

    /// The signed withdrawal of a site, to pass on.
    pub fn withdrawal(&self, site: &SiteId) -> Option<&Envelope> {
        self.sites
            .get(site)
            .and_then(|held| held.withdrawal.as_ref())
            .map(|(_, envelope)| envelope)
    }

    /// Verifies a record and compares it with what is held. Nothing is
    /// changed.
    ///
    /// # Errors
    ///
    /// * Those of [`SiteRecord::open`].
    /// * [`NetworkCode::SiteWithdrawn`].
    /// * [`NetworkCode::SiteEquivocation`] if another statement with the same
    ///   number is held. The one that came first counts.
    /// * [`NetworkCode::SiteChainBroken`] if it has the next number and names
    ///   another record before it than the one that is held.
    /// * [`NetworkCode::SealHistoryInvalid`] if it is sealed and what is held
    ///   is not, or the reverse, or the epoch goes back, also if there are
    ///   numbers between the two.
    pub fn check(
        &self,
        envelope: &Envelope,
        now: u64,
    ) -> Result<(SiteRecord, Standing), NetworkError> {
        let record = SiteRecord::open(envelope, now)?;
        let Some(held) = self.sites.get(&record.site) else {
            return Ok((record, Standing::Newer));
        };
        if record.seq <= held.withdrawn_up_to() {
            return Err(NetworkError::new(
                NetworkCode::SiteWithdrawn,
                format!("version {} of {} was withdrawn", record.seq, record.site),
            ));
        }
        let same_number = held.chain.iter().find(|(other, _)| other.seq == record.seq);
        if let Some((_, other)) = same_number
            && other.id() != envelope.id()
        {
            return Err(NetworkError::new(
                NetworkCode::SiteEquivocation,
                format!("{} signed two versions {}", record.site, record.seq),
            ));
        }
        let Some((newest, newest_envelope)) = held.chain.last() else {
            return Ok((record, Standing::Newer));
        };
        let standing = if record.seq > newest.seq {
            let next = newest.seq.checked_add(1) == Some(record.seq);
            if next && !record.follows(newest, newest_envelope) {
                return Err(chain_broken(&record));
            }
            check_sealing(newest, &record)?;
            Standing::Newer
        } else if record.seq == newest.seq {
            Standing::Newest
        } else {
            check_sealing(&record, newest)?;
            Standing::Older
        };
        Ok((record, standing))
    }

    /// Verifies a record and takes it if it is newer. If numbers were left
    /// out, the records before the gap are forgotten, because the chain no
    /// longer leads to them.
    ///
    /// # Errors
    ///
    /// Those of [`SiteBook::check`].
    pub fn insert(
        &mut self,
        envelope: &Envelope,
        now: u64,
    ) -> Result<(SiteRecord, Standing), NetworkError> {
        let (record, standing) = self.check(envelope, now)?;
        if standing == Standing::Newer {
            let held = self.sites.entry(record.site).or_default();
            let continues = held
                .chain
                .last()
                .is_some_and(|(last, last_envelope)| record.follows(last, last_envelope));
            if !continues {
                held.chain.clear();
            }
            if held.chain.len() >= MAX_HISTORY {
                held.chain.remove(0);
            }
            held.chain.push((record.clone(), envelope.clone()));
        }
        Ok((record, standing))
    }

    /// Takes a chain of records, oldest first, as a site package has it.
    /// Returns the newest record of the chain and how it compares.
    ///
    /// # Errors
    ///
    /// Those of [`verify_chain`] and [`SiteBook::check`]; nothing is changed
    /// then. [`NetworkCode::SiteRecordInvalid`] for a chain without a record.
    pub fn insert_chain(
        &mut self,
        chain: &[Envelope],
        now: u64,
    ) -> Result<(SiteRecord, Standing), NetworkError> {
        let records = verify_chain(chain, now)?;
        let (Some(newest), Some(envelope)) = (records.last(), chain.last()) else {
            return Err(invalid("there is no record"));
        };
        let (record, standing) = self.check(envelope, now)?;
        let withdrawn = self.withdrawn_up_to(&newest.site);
        let mut changed = self.clone();
        for (record, envelope) in records.iter().zip(chain) {
            if record.seq > withdrawn {
                changed.insert(envelope, now)?;
            }
        }
        *self = changed;
        Ok((record, standing))
    }

    /// Verifies a withdrawal and remembers it if it goes further than what was
    /// withdrawn before. Returns it and whether it did.
    ///
    /// # Errors
    ///
    /// Those of [`SiteWithdrawal::open`].
    pub fn withdraw(
        &mut self,
        envelope: &Envelope,
        now: u64,
    ) -> Result<(SiteWithdrawal, bool), NetworkError> {
        let withdrawal = SiteWithdrawal::open(envelope, now)?;
        let further = withdrawal.seq_after > self.withdrawn_up_to(&withdrawal.site);
        if further {
            let held = self.sites.entry(withdrawal.site).or_default();
            held.withdrawal = Some((withdrawal.clone(), envelope.clone()));
        }
        Ok((withdrawal, further))
    }

    /// Gives a site a petname. A site can have several.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SiteNameInvalid`]; [`NetworkCode::SiteNameTaken`] if the
    /// name stands for another site.
    pub fn set_name(&mut self, name: &str, site: SiteId) -> Result<(), NetworkError> {
        validate_name(name)?;
        if let Some(other) = self.names.get(name)
            && *other != site
        {
            return Err(NetworkError::new(
                NetworkCode::SiteNameTaken,
                format!("{name} stands for {other}"),
            ));
        }
        self.names.insert(name.to_owned(), site);
        Ok(())
    }

    /// The petnames of a site.
    pub fn names_of(&self, site: &SiteId) -> Vec<&str> {
        self.names
            .iter()
            .filter(|(_, named)| *named == site)
            .map(|(name, _)| name.as_str())
            .collect()
    }

    /// The site a text stands for: a petname, or a whole identifier.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SiteIdInvalid`].
    pub fn resolve(&self, text: &str) -> Result<SiteId, NetworkError> {
        match self.names.get(text) {
            Some(site) => Ok(*site),
            None => text.parse::<SiteId>(),
        }
    }

    /// The JSON document of the book.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no book causes.
    pub fn to_json(&self) -> Result<String, NetworkError> {
        let sites: Vec<HeldFile> = self
            .sites
            .iter()
            .map(|(site, held)| HeldFile {
                site: *site,
                chain: self.history(site),
                aside: held.aside.as_ref().map(|(_, envelope)| envelope.clone()),
                withdrawal: held
                    .withdrawal
                    .as_ref()
                    .map(|(_, envelope)| envelope.clone()),
                created: held.created.clone(),
            })
            .collect();
        to_document(&SitesFile {
            schema_version: SCHEMA_VERSION,
            kind: SITES_KIND.to_owned(),
            sites,
            names: self.names.clone(),
        })
    }

    /// Reads the document of [`SiteBook::to_json`]. Every signature and every
    /// chain is verified again; the clock is not asked, because the records
    /// were in time when they were taken.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`].
    pub fn from_json(text: &str) -> Result<SiteBook, NetworkError> {
        let file: SitesFile = from_document(text)?;
        check_header(file.schema_version, &file.kind, SITES_KIND)?;
        let bad = |detail: String| NetworkError::new(NetworkCode::StateInvalid, detail);
        let mut book = SiteBook::default();
        for entry in file.sites {
            let site = entry.site;
            let held = read_held(&entry).map_err(|error| bad(format!("{site}: {error}")))?;
            if book.sites.insert(site, held).is_some() {
                return Err(bad(format!("{site} is there twice")));
            }
        }
        for (name, site) in file.names {
            book.set_name(&name, site)
                .map_err(|error| bad(error.detail))?;
        }
        Ok(book)
    }
}

fn read_held(entry: &HeldFile) -> Result<Held, NetworkError> {
    let records = verify_chain(&entry.chain, u64::MAX)?;
    if records.iter().any(|record| record.site != entry.site) {
        return Err(invalid("a record belongs to another site"));
    }
    let aside = match &entry.aside {
        Some(envelope) => {
            let record = SiteRecord::open(envelope, u64::MAX)?;
            if record.site != entry.site {
                return Err(invalid("a record belongs to another site"));
            }
            Some((record, envelope.clone()))
        }
        None => None,
    };
    let withdrawal = match &entry.withdrawal {
        Some(envelope) => {
            let withdrawal = SiteWithdrawal::open(envelope, u64::MAX)?;
            if withdrawal.site != entry.site {
                return Err(invalid("the withdrawal belongs to another site"));
            }
            Some((withdrawal, envelope.clone()))
        }
        None => None,
    };
    if let Some(title) = &entry.created
        && clean_title(title) != *title
    {
        return Err(invalid("the title is not usable"));
    }
    Ok(Held {
        chain: records
            .into_iter()
            .zip(entry.chain.iter().cloned())
            .collect(),
        aside,
        withdrawal,
        created: entry.created.clone(),
    })
}

/// Stores the files of a site and makes the list of them.
#[derive(Debug, Clone, Default)]
pub struct TreeBuilder {
    entries: Vec<TreeEntry>,
}

impl TreeBuilder {
    /// Stores one file, reading it to its end. Never more than one chunk is
    /// held in memory.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SitePathInvalid`], [`NetworkCode::FileTooLarge`],
    /// [`NetworkCode::SiteSourceUnreadable`] and those of
    /// [`BlobStore::put`]. What was stored before stays in the store until
    /// the next garbage collection.
    pub fn add_file(
        &mut self,
        store: &mut dyn BlobStore,
        path: &str,
        source: &mut dyn Read,
    ) -> Result<(), NetworkError> {
        validate_path(path)?;
        let mut chunks: Vec<ContentId> = Vec::new();
        let mut size: u64 = 0;
        let mut buffer: Vec<u8> = Vec::new();
        loop {
            read_chunk(source, &mut buffer).map_err(|error| {
                NetworkError::new(
                    NetworkCode::SiteSourceUnreadable,
                    format!("cannot read {path:?}: {error}"),
                )
            })?;
            if buffer.is_empty() {
                break;
            }
            if chunks.len() >= MAX_FILE_CHUNKS {
                return Err(NetworkError::new(
                    NetworkCode::FileTooLarge,
                    format!("{path:?} has more than {MAX_FILE_SIZE} bytes"),
                ));
            }
            size = size.saturating_add(buffer.len() as u64);
            chunks.push(store.put(&buffer)?);
            if buffer.len() < CHUNK_SIZE {
                break;
            }
        }
        let manifest = FileManifest::new(size, chunks)?;
        let file = store.put(&manifest.to_bytes()?)?;
        self.entries.push(TreeEntry {
            path: path.to_owned(),
            file,
            size,
            media_type: media_type_for(path).to_owned(),
        });
        Ok(())
    }

    /// Stores one file whose bytes are in memory.
    ///
    /// # Errors
    ///
    /// Those of [`TreeBuilder::add_file`].
    pub fn add_bytes(
        &mut self,
        store: &mut dyn BlobStore,
        path: &str,
        bytes: &[u8],
    ) -> Result<(), NetworkError> {
        let mut source: &[u8] = bytes;
        self.add_file(store, path, &mut source)
    }

    /// Stores the list of the files and returns its identifier, the root of
    /// this version of the site.
    ///
    /// # Errors
    ///
    /// Those of [`TreeManifest::validate`] and [`TreeManifest::to_bytes`],
    /// and those of [`BlobStore::put`].
    pub fn finish(self, store: &mut dyn BlobStore) -> Result<ContentId, NetworkError> {
        let tree = TreeManifest::new(self.entries)?;
        store.put(&tree.to_bytes()?)
    }
}

/// Fills the buffer with the next chunk; a shorter one, or none, at the end.
pub(crate) fn read_chunk(source: &mut dyn Read, buffer: &mut Vec<u8>) -> io::Result<()> {
    buffer.clear();
    source.take(CHUNK_SIZE as u64).read_to_end(buffer)?;
    Ok(())
}

/// The number of the version after this record, and the record.
///
/// # Errors
///
/// Those of [`SiteRecord::open`]; [`NetworkCode::SiteRecordInvalid`] if it is a
/// record of another site.
pub(crate) fn next_number(
    site: &SiteId,
    previous: Option<&Envelope>,
) -> Result<(u64, Option<SiteRecord>), NetworkError> {
    let Some(envelope) = previous else {
        return Ok((1, None));
    };
    // Its own record; the clock may have been set back since.
    let record = SiteRecord::open(envelope, u64::MAX)?;
    if record.site != *site {
        return Err(invalid("the previous record is one of another site"));
    }
    let seq = record
        .seq
        .checked_add(1)
        .ok_or_else(|| invalid("there is no number after the last one"))?;
    Ok((seq, Some(record)))
}

/// Signs the next version of a site, open or sealed. It is never signed if it
/// does not keep to what the previous record says about sealing.
pub(crate) fn sign_record(
    secret: &SiteSecret,
    previous: Option<&Envelope>,
    root: ContentId,
    title: &str,
    sealed: Option<SealedPart>,
    now: u64,
) -> Result<(Envelope, SiteRecord), NetworkError> {
    let site = secret.site_id();
    let (seq, before) = next_number(&site, previous)?;
    let record = SiteRecord {
        site,
        seq,
        published_at: now,
        root,
        title: clean_title(title),
        previous: previous.map(Envelope::id),
        sealed,
    };
    if let Some(before) = &before {
        check_sealing(before, &record)?;
    }
    let envelope = Envelope::seal_site(secret, SiteRecord::KIND, &record)?;
    Ok((envelope, record))
}

/// Signs the next version of an open site, whose files are stored already.
/// [`crate::sealed::sign_sealed_version`] is the one for a sealed site.
///
/// # Errors
///
/// Those of [`SiteRecord::open`] for the previous record;
/// [`NetworkCode::SiteRecordInvalid`] if it is one of another site;
/// [`NetworkCode::SealHistoryInvalid`] if the site is sealed, by its key or by
/// the previous record.
pub fn sign_version(
    secret: &SiteSecret,
    previous: Option<&Envelope>,
    root: ContentId,
    title: &str,
    now: u64,
) -> Result<(Envelope, SiteRecord), NetworkError> {
    check_open_key(secret)?;
    sign_record(secret, previous, root, title, None, now)
}

/// Refuses the key of a sealed site for an open version.
fn check_open_key(secret: &SiteSecret) -> Result<(), NetworkError> {
    if secret.sealed {
        return Err(NetworkError::new(
            NetworkCode::SealHistoryInvalid,
            format!("{} was made as a sealed site", secret.site_id()),
        ));
    }
    Ok(())
}

/// Publishes a version of an open site: stores every file as chunks and
/// manifests and signs the record. The store then holds everything, and nothing is
/// pinned yet.
///
/// # Errors
///
/// Those of [`TreeBuilder`] and [`sign_version`].
pub fn publish(
    store: &mut dyn BlobStore,
    secret: &SiteSecret,
    previous: Option<&Envelope>,
    files: impl IntoIterator<Item = (String, Vec<u8>)>,
    title: &str,
    now: u64,
) -> Result<(Envelope, SiteRecord), NetworkError> {
    // Before anything is stored that everybody can read.
    check_open_key(secret)?;
    let mut builder = TreeBuilder::default();
    for (path, bytes) in files {
        builder.add_bytes(store, &path, &bytes)?;
    }
    let root = builder.finish(store)?;
    sign_version(secret, previous, root, title, now)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::blobstore::{MemoryStore, Walk};
    use crate::testing::{Scratch, sealed_secret, secret, site_secret};

    const NOW: u64 = 1_800_000_000;

    fn root(text: &str) -> ContentId {
        ContentId::of(text.as_bytes())
    }

    /// A chain of this many versions of site 1.
    fn chain(count: u64) -> Vec<Envelope> {
        let mut chain: Vec<Envelope> = Vec::new();
        for number in 1..=count {
            let content = root(&number.to_string());
            let next = sign_version(&site_secret(1), chain.last(), content, "a title", NOW);
            chain.push(next.expect("signed").0);
        }
        chain
    }

    fn code<T: fmt::Debug>(result: Result<T, NetworkError>) -> NetworkCode {
        result.expect_err("refused").code
    }

    fn sealed(number: u8, record: &SiteRecord) -> Envelope {
        Envelope::seal_site(&site_secret(number), SiteRecord::KIND, record).expect("sealed")
    }

    fn standing(result: Result<(SiteRecord, Standing), NetworkError>) -> Standing {
        result.expect("accepted").1
    }

    #[test]
    fn an_identifier_is_not_that_of_a_node() {
        let id = site_secret(1).site_id();
        let text = id.to_string();
        assert_eq!(text.len(), 53);
        assert!(text.starts_with('s'));
        assert_eq!(text.parse::<SiteId>(), Ok(id));
        let node = secret(1).node_id().to_string();
        assert_eq!(code(node.parse::<SiteId>()), NetworkCode::SiteIdInvalid);
        assert!(text.parse::<crate::NodeId>().is_err());
        assert_eq!(format!("{:?}", site_secret(1)), "SiteSecret(..)");
    }

    #[test]
    fn a_key_file_is_private_and_never_replaced() {
        let scratch = Scratch::new("site-key");
        let id = site_secret(1).site_id();
        let path = site_key_path(scratch.path(), &id);
        assert_eq!(code(load_site_key(&path)), NetworkCode::SiteKeyMissing);
        write_new_site_key(&path, &site_secret(1)).expect("written");
        assert_eq!(load_site_key(&path).expect("read").site_id(), id);
        let again = write_new_site_key(&path, &site_secret(1));
        assert_eq!(code(again), NetworkCode::SiteKeyExists);
        // A node key is no site key.
        let other = scratch.path().join("node-key.json");
        crate::identity::write_new(&other, &secret(1)).expect("written");
        assert_eq!(code(load_site_key(&other)), NetworkCode::SiteKeyFormat);
        let open = std::fs::Permissions::from_mode(0o640);
        std::fs::set_permissions(&path, open).expect("mode set");
        assert_eq!(code(load_site_key(&path)), NetworkCode::SiteKeyPermissions);
    }

    #[test]
    fn the_key_file_of_a_sealed_site_says_so_and_no_other_does() {
        let scratch = Scratch::new("site-key-sealed");
        let node_key = secret(1);
        let read = |name: &str| std::fs::read_to_string(scratch.path().join(name)).expect("read");
        let seed = "01".repeat(32);
        let begin = format!(r#"{{"schema_version":1,"kind":"{SITE_KEY_KIND}","seed":"{seed}""#);

        // That of an open site has the bytes it always had.
        let open = scratch.path().join("open");
        write_new_site_key(&open, &site_secret(1)).expect("written");
        assert_eq!(read("open"), format!("{begin}}}\n"));
        assert!(!load_site_key(&open).expect("read").is_sealed());

        let sealed = scratch.path().join("sealed");
        write_new_site_key(&sealed, &sealed_secret(1)).expect("written");
        assert_eq!(read("sealed"), format!("{begin},\"sealed\":true}}\n"));
        let secret = load_site_key(&sealed).expect("read");
        assert!(secret.is_sealed());
        assert_eq!(secret.site_id(), site_secret(1).site_id());

        // A node is not sealed.
        let node = scratch.path().join("node");
        crate::identity::write_new(&node, &node_key).expect("written");
        assert!(crate::identity::load(&node).is_ok());
        let text = read("node").replace("\"}", "\",\"sealed\":true}");
        std::fs::write(&node, text).expect("written");
        let refused = crate::identity::load(&node).expect_err("refused");
        assert_eq!(refused.code, NetworkCode::KeyFormat);
    }

    #[test]
    fn an_open_version_is_never_signed_with_the_key_of_a_sealed_site() {
        let refused = NetworkCode::SealHistoryInvalid;
        let secret = sealed_secret(1);
        // Nothing else says here that the site is sealed.
        let signed = sign_version(&secret, None, root("x"), "", NOW);
        assert_eq!(code(signed), refused);
        let mut store = MemoryStore::new();
        let files = [("a".to_owned(), b"private".to_vec())];
        let published = publish(&mut store, &secret, None, files, "", NOW);
        assert_eq!(code(published), refused);
        assert!(store.ids().expect("listed").is_empty());
        // A sealed one is.
        let sealed = sign_record(&secret, None, root("x"), "", Some(part(1, "a")), NOW);
        assert!(sealed.is_ok());
    }

    #[test]
    fn a_record_is_checked() {
        let good = SiteRecord {
            site: site_secret(1).site_id(),
            seq: 1,
            published_at: NOW,
            root: root("x"),
            title: "é".repeat(MAX_TITLE),
            previous: None,
            sealed: None,
        };
        assert_eq!(SiteRecord::open(&sealed(1, &good), NOW), Ok(good.clone()));
        // Signed by another key.
        let result = SiteRecord::open(&sealed(2, &good), NOW);
        assert_eq!(code(result), NetworkCode::SiteRecordInvalid);
        for change in 0..5 {
            let mut record = good.clone();
            match change {
                0 => record.seq = 0,
                1 => record.seq = 2,
                2 => record.previous = Some(root("y")),
                3 => record.title.push('x'),
                _ => record.title = "a\u{1b}[31m".to_owned(),
            }
            let result = SiteRecord::open(&sealed(1, &record), NOW);
            assert_eq!(code(result), NetworkCode::SiteRecordInvalid, "{change}");
        }
        let early = NOW - MAX_CLOCK_LEAD;
        assert!(SiteRecord::open(&sealed(1, &good), early).is_ok());
        let result = SiteRecord::open(&sealed(1, &good), early - 1);
        assert_eq!(code(result), NetworkCode::SiteRecordFuture);
        // A withdrawal is no record.
        let withdrawal = SiteWithdrawal::sign(&site_secret(1), 1, NOW).expect("signed");
        let result = SiteRecord::open(&withdrawal, NOW);
        assert_eq!(code(result), NetworkCode::EnvelopeKind);
    }

    /// What the record of a sealed version says, with a commitment made of this
    /// digit.
    fn part(epoch: u64, digit: &str) -> SealedPart {
        SealedPart {
            v: SEALED_VERSION,
            epoch,
            commit: digit.repeat(64),
        }
    }

    /// Signs a sealed version after this one.
    fn sign_part(
        previous: Option<&Envelope>,
        part: Option<SealedPart>,
    ) -> Result<Envelope, NetworkError> {
        let signed = sign_record(&site_secret(1), previous, root("x"), "", part, NOW);
        signed.map(|(envelope, _)| envelope)
    }

    /// Signs what no tool of ours would sign.
    fn forge(seq: u64, previous: &Envelope, part: Option<SealedPart>) -> Envelope {
        let record = SiteRecord {
            site: site_secret(1).site_id(),
            seq,
            published_at: NOW,
            root: root("x"),
            title: String::new(),
            previous: Some(previous.id()),
            sealed: part,
        };
        sealed(1, &record)
    }

    #[test]
    fn the_record_of_an_open_site_has_the_bytes_it_always_had() {
        let site = site_secret(1).site_id();
        let id = root("x");
        let record = sign_version(&site_secret(1), None, id, "a title", NOW);
        let (envelope, record) = record.expect("signed");
        let text = format!(
            "{{\"site\":\"{site}\",\"seq\":1,\"published_at\":{NOW},\"root\":\"{id}\",\
             \"title\":\"a title\",\"previous\":null}}"
        );
        assert_eq!(serde_json::to_string(&record).expect("written"), text);
        // The same bytes are what was signed.
        let json = serde_json::to_string(&envelope).expect("written");
        let value: serde_json::Value = serde_json::from_str(&json).expect("JSON");
        assert_eq!(value["payload"], text.as_str());
        // There is one way only to say that a site is open.
        let null = text.replace("null}", "null,\"sealed\":null}");
        assert!(serde_json::from_str::<SiteRecord>(&text).is_ok());
        assert!(serde_json::from_str::<SiteRecord>(&null).is_err());
    }

    /// The record as it was before there were sealed sites.
    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct OldRecord {
        site: SiteId,
        seq: u64,
        published_at: u64,
        root: ContentId,
        title: String,
        previous: Option<ContentId>,
    }

    #[test]
    fn an_old_node_refuses_a_sealed_record_and_reads_an_open_one() {
        let open = sign_part(None, None).expect("signed");
        assert!(open.open_site::<OldRecord>(SiteRecord::KIND).is_ok());
        let sealed = sign_part(None, Some(part(1, "a"))).expect("signed");
        let result = sealed.open_site::<OldRecord>(SiteRecord::KIND);
        assert_eq!(code(result), NetworkCode::EnvelopeInvalid);
    }

    #[test]
    fn the_sealed_part_of_a_record_is_checked() {
        let good = sign_part(None, Some(part(1, "a"))).expect("signed");
        let record = SiteRecord::open(&good, NOW).expect("opened");
        assert_eq!(record.sealed, Some(part(1, "a")));
        for change in 0..5 {
            let mut record = record.clone();
            let mut part = part(1, "a");
            match change {
                0 => part.v = 2,
                1 => part.epoch = 0,
                2 => part.commit = "A".repeat(64),
                3 => part.commit.push('a'),
                _ => record.title = "open".to_owned(),
            }
            record.sealed = Some(part);
            let result = SiteRecord::open(&sealed(1, &record), NOW);
            assert_eq!(code(result), NetworkCode::SealFormInvalid, "{change}");
        }
    }

    #[test]
    fn a_record_that_is_still_needed_outlives_a_gap_in_the_chain() {
        let site = site_secret(1).site_id();
        let first = sign_part(None, Some(part(1, "a"))).expect("signed");
        let first_record = SiteRecord::open(&first, NOW).expect("opened");
        let mut later = first_record.clone();
        later.seq = 5;
        later.root = root("y");
        later.previous = Some(root("z"));
        let later = sealed(1, &later);
        let mut book = SiteBook::default();
        book.insert(&first, NOW).expect("accepted");
        let mut other = book.clone();
        other.insert(&later, NOW).expect("accepted");
        assert_eq!(other.version(&site, &root("x")), None);

        book.set_aside(&site, &root("x"));
        // One that is not known changes nothing.
        book.set_aside(&site, &root("unknown"));
        book.insert(&later, NOW).expect("accepted");
        assert_eq!(book.version(&site, &root("x")), Some(&first_record));
        assert_eq!(book.history(&site), [later]);
        let text = book.to_json().expect("written");
        let read = SiteBook::from_json(&text).expect("read");
        assert_eq!(read, book);
        book.release(&site);
        assert_eq!(book, other);
        // A book without such a record is written as it always was.
        let text = book.to_json().expect("written");
        assert!(!text.contains("aside"));
        assert_eq!(SiteBook::from_json(&text), Ok(book));
    }

    #[test]
    fn an_epoch_never_goes_back() {
        let first = sign_part(None, Some(part(2, "a"))).expect("signed");
        for (epoch, digit, allowed) in [
            (2, "a", true),
            (3, "b", true),
            (9, "b", true),
            (1, "a", false),
            (1, "b", false),
            (2, "b", false),
            (3, "a", false),
        ] {
            let next = Some(part(epoch, digit));
            let refused = NetworkCode::SealHistoryInvalid;
            let signed = sign_part(Some(&first), next.clone());
            assert_eq!(signed.is_ok(), allowed, "{epoch} {digit}");
            // The next number, and one after a gap.
            for seq in [2, 5] {
                let envelope = forge(seq, &first, next.clone());
                let mut book = SiteBook::default();
                book.insert(&first, NOW).expect("accepted");
                let result = book.insert(&envelope, NOW);
                if allowed {
                    assert_eq!(standing(result), Standing::Newer);
                    let chain = [first.clone(), envelope];
                    assert_eq!(verify_chain(&chain, NOW).is_ok(), seq == 2);
                } else {
                    assert_eq!(code(result), refused, "{epoch} {digit} {seq}");
                    if seq == 2 {
                        let chain = [first.clone(), envelope];
                        assert_eq!(code(verify_chain(&chain, NOW)), refused);
                    }
                }
            }
        }
        // An older record that contradicts the newest one is refused as well.
        let late = forge(5, &first, Some(part(2, "a")));
        let mut book = SiteBook::default();
        book.insert(&late, NOW).expect("accepted");
        let result = book.check(&forge(4, &first, Some(part(3, "b"))), NOW);
        assert_eq!(code(result), NetworkCode::SealHistoryInvalid);
    }

    #[test]
    fn a_sealed_site_never_becomes_open() {
        let refused = NetworkCode::SealHistoryInvalid;
        for (before, after) in [(Some(part(1, "a")), None), (None, Some(part(1, "a")))] {
            let first = sign_part(None, before).expect("signed");
            assert_eq!(code(sign_part(Some(&first), after.clone())), refused);
            let mut book = SiteBook::default();
            book.insert(&first, NOW).expect("accepted");
            for seq in [2, 7] {
                let forged = forge(seq, &first, after.clone());
                assert_eq!(code(book.insert(&forged, NOW)), refused);
            }
            let chain = [first.clone(), forge(2, &first, after.clone())];
            assert_eq!(code(verify_chain(&chain, NOW)), refused);
            assert_eq!(book.history(&site_secret(1).site_id()), vec![first]);
        }
        // Also not with the function for open sites.
        let first = sign_part(None, Some(part(1, "a"))).expect("signed");
        let open = sign_version(&site_secret(1), Some(&first), root("x"), "", NOW);
        assert_eq!(code(open), refused);
    }

    #[test]
    fn a_version_is_found_by_its_epoch() {
        let mut chain: Vec<Envelope> = Vec::new();
        for (epoch, digit) in [(1, "a"), (1, "a"), (2, "b")] {
            let next = sign_part(chain.last(), Some(part(epoch, digit)));
            chain.push(next.expect("signed"));
        }
        let site = site_secret(1).site_id();
        let mut book = SiteBook::default();
        book.insert_chain(&chain, NOW).expect("accepted");
        let number = |book: &SiteBook, epoch| book.of_epoch(&site, epoch).map(|(r, _)| r.seq);
        assert_eq!(number(&book, 1), Some(2));
        assert_eq!(number(&book, 2), Some(3));
        assert_eq!(number(&book, 3), None);
        assert_eq!(book.version(&site, &root("x")).map(|r| r.seq), Some(3));
        assert_eq!(book.version(&site, &root("y")), None);
        let withdrawal = SiteWithdrawal::sign(&site_secret(1), 2, NOW).expect("signed");
        book.withdraw(&withdrawal, NOW).expect("accepted");
        assert_eq!(number(&book, 1), None);
        assert_eq!(number(&book, 2), Some(3));
    }

    #[test]
    fn the_history_is_a_chain() {
        let chain = chain(4);
        let records = verify_chain(&chain, NOW).expect("verified");
        let numbers: Vec<u64> = records.iter().map(|record| record.seq).collect();
        assert_eq!(numbers, [1, 2, 3, 4]);
        assert_eq!(records[3].previous, Some(chain[2].id()));
        // A part of it is a chain as well, but one with a gap is not.
        assert!(verify_chain(&chain[1..3], NOW).is_ok());
        let gap = [chain[0].clone(), chain[2].clone()];
        assert_eq!(code(verify_chain(&gap, NOW)), NetworkCode::SiteChainBroken);
        // Another first version, and the rest does not fit.
        let other = sign_version(&site_secret(1), None, root("other"), "", NOW);
        let forged = [other.expect("signed").0, chain[1].clone()];
        assert_eq!(
            code(verify_chain(&forged, NOW)),
            NetworkCode::SiteChainBroken
        );
        let foreign = sign_version(&site_secret(2), Some(&chain[0]), root("x"), "", NOW);
        assert_eq!(code(foreign), NetworkCode::SiteRecordInvalid);
    }

    #[test]
    fn only_a_newer_record_replaces() {
        let chain = chain(5);
        let site = site_secret(1).site_id();
        let mut book = SiteBook::default();
        assert_eq!(standing(book.insert(&chain[0], NOW)), Standing::Newer);
        assert_eq!(standing(book.insert(&chain[1], NOW)), Standing::Newer);
        assert_eq!(standing(book.insert(&chain[1], NOW)), Standing::Newest);
        assert_eq!(standing(book.insert(&chain[0], NOW)), Standing::Older);
        assert_eq!(book.history(&site), chain[..2].to_vec());

        // The same number twice: the first counts.
        let second = sign_version(&site_secret(1), Some(&chain[0]), root("evil"), "", NOW);
        let result = book.insert(&second.expect("signed").0, NOW);
        assert_eq!(code(result), NetworkCode::SiteEquivocation);
        let first = sign_version(&site_secret(1), None, root("evil"), "", NOW);
        let first = first.expect("signed").0;
        let result = book.insert(&first, NOW);
        assert_eq!(code(result), NetworkCode::SiteEquivocation);
        // The next number, but not after the record that is held.
        let two = sign_version(&site_secret(1), Some(&first), root("2"), "", NOW);
        let two = two.expect("signed").0;
        let three = sign_version(&site_secret(1), Some(&two), root("3"), "", NOW);
        let result = book.insert(&three.expect("signed").0, NOW);
        assert_eq!(code(result), NetworkCode::SiteChainBroken);
        assert_eq!(book.history(&site), chain[..2].to_vec());

        // A gap: the chain begins anew.
        assert_eq!(standing(book.insert(&chain[4], NOW)), Standing::Newer);
        assert_eq!(book.history(&site), chain[4..].to_vec());
    }

    #[test]
    fn the_history_is_bounded() {
        let chain = chain(MAX_HISTORY as u64 + 2);
        let mut book = SiteBook::default();
        for envelope in &chain {
            book.insert(envelope, NOW).expect("accepted");
        }
        let history = book.history(&site_secret(1).site_id());
        assert_eq!(history, chain[2..].to_vec());
        assert!(verify_chain(&history, NOW).is_ok());
    }

    #[test]
    fn a_withdrawal_is_remembered() {
        let chain = chain(3);
        let site = site_secret(1).site_id();
        let mut book = SiteBook::default();
        book.insert(&chain[0], NOW).expect("accepted");
        book.insert(&chain[1], NOW).expect("accepted");
        let one = SiteWithdrawal::sign(&site_secret(1), 1, NOW).expect("signed");
        let two = SiteWithdrawal::sign(&site_secret(1), 2, NOW).expect("signed");
        let roots = [root("1"), root("2")];
        assert!(!book.is_withdrawn(&site, &roots[0]));
        assert!(book.withdraw(&one, NOW).expect("accepted").1);
        assert!(book.current(&site).is_some());
        assert!(book.is_withdrawn(&site, &roots[0]));
        assert!(!book.is_withdrawn(&site, &roots[1]));
        assert!(book.withdraw(&two, NOW).expect("accepted").1);
        assert!(!book.withdraw(&one, NOW).expect("accepted").1);
        assert_eq!(book.withdrawal(&site), Some(&two));
        assert!(book.current(&site).is_none() && book.newest(&site).is_some());

        let text = book.to_json().expect("written");
        let mut book = SiteBook::from_json(&text).expect("read");
        for envelope in &chain[..2] {
            let result = book.insert(envelope, NOW);
            assert_eq!(code(result), NetworkCode::SiteWithdrawn);
        }
        assert_eq!(standing(book.insert(&chain[2], NOW)), Standing::Newer);
        assert!(book.current(&site).is_some());

        // Only the site itself withdraws.
        let withdrawal = SiteWithdrawal {
            site,
            seq_after: 9,
            at: NOW,
        };
        let forged = Envelope::seal_site(&site_secret(2), SiteWithdrawal::KIND, &withdrawal);
        let result = book.withdraw(&forged.expect("sealed"), NOW);
        assert_eq!(code(result), NetworkCode::SiteRecordInvalid);
    }

    #[test]
    fn a_chain_is_taken_as_a_whole() {
        let chain = chain(4);
        let site = site_secret(1).site_id();
        let mut book = SiteBook::default();
        let result = book.insert_chain(&chain[..2], NOW);
        assert_eq!(standing(result), Standing::Newer);
        let result = book.insert_chain(&chain, NOW);
        assert_eq!(standing(result), Standing::Newer);
        assert_eq!(book.history(&site), chain);
        let result = book.insert_chain(&chain[..2], NOW);
        assert_eq!(standing(result), Standing::Older);
        let none = book.insert_chain(&[], NOW);
        assert_eq!(code(none), NetworkCode::SiteRecordInvalid);
        let before = book.clone();
        let other = sign_version(&site_secret(1), None, root("other"), "", NOW);
        let result = book.insert_chain(&[other.expect("signed").0], NOW);
        assert_eq!(code(result), NetworkCode::SiteEquivocation);
        assert_eq!(book, before);
    }

    #[test]
    fn petnames_are_local_and_unique() {
        let one = site_secret(1).site_id();
        let two = site_secret(2).site_id();
        let mut book = SiteBook::default();
        book.set_name("blog", one).expect("named");
        book.set_name("blog", one).expect("again");
        book.set_name("my-blog-2", one).expect("a second name");
        let taken = book.set_name("blog", two);
        assert_eq!(code(taken), NetworkCode::SiteNameTaken);
        assert_eq!(book.names_of(&one), ["blog", "my-blog-2"]);
        assert_eq!(book.resolve("blog"), Ok(one));
        assert_eq!(book.resolve(&two.to_string()), Ok(two));
        assert_eq!(code(book.resolve("other")), NetworkCode::SiteIdInvalid);
        let long = "a".repeat(MAX_NAME + 1);
        for wrong in ["", "Blog", "my blog", "a.b", "é", long.as_str()] {
            let result = book.set_name(wrong, one);
            assert_eq!(code(result), NetworkCode::SiteNameInvalid, "{wrong}");
        }
    }

    #[test]
    fn the_book_reads_back_and_is_verified() {
        let chain = chain(3);
        let site = site_secret(1).site_id();
        let mut book = SiteBook::default();
        book.insert_chain(&chain, NOW).expect("accepted");
        book.set_name("blog", site).expect("named");
        book.created(site_secret(2).site_id(), "new\n");
        assert_eq!(book.created_title(&site_secret(2).site_id()), Some("new"));
        assert_eq!(book.created_title(&site), None);
        let text = book.to_json().expect("written");
        assert_eq!(SiteBook::from_json(&text), Ok(book));
        for wrong in [
            text.replace(SITES_KIND, "tur-network-other"),
            text.replace("a title", "a tittle"),
            text.replace("\"blog\"", "\"Blog\""),
            text.replace("\"names\"", "\"more\": 1, \"names\""),
            // The records of site 1 under the name of another.
            text.replacen(
                &format!("\"site\": \"{site}\""),
                &format!("\"site\": \"{}\"", site_secret(3).site_id()),
                1,
            ),
        ] {
            assert_ne!(wrong, text);
            let result = SiteBook::from_json(&wrong);
            assert_eq!(code(result), NetworkCode::StateInvalid);
        }
    }

    #[test]
    fn publishing_stores_everything_and_signs_it() {
        let mut store = MemoryStore::new();
        let files = |text: &str| {
            vec![
                ("index.html".to_owned(), text.as_bytes().to_vec()),
                ("a/empty".to_owned(), Vec::new()),
                ("a/two.bin".to_owned(), vec![1u8; 2 * CHUNK_SIZE]),
            ]
        };
        let secret = site_secret(1);
        let first = publish(&mut store, &secret, None, files("one"), "My\nsite", NOW);
        let (envelope, record) = first.expect("published");
        assert_eq!(SiteRecord::open(&envelope, NOW), Ok(record.clone()));
        assert_eq!((record.seq, record.title.as_str()), (1, "Mysite"));
        let walk = Walk::of(&store, &record.root).expect("walked");
        assert_eq!(walk.first_missing(&store), None);
        let bytes = store.get(&record.root).expect("read").expect("there");
        let tree = TreeManifest::from_bytes(&bytes).expect("a tree");
        let found: Vec<(&str, u64)> = tree
            .entries
            .iter()
            .map(|entry| (entry.path.as_str(), entry.size))
            .collect();
        let large = 2 * CHUNK_SIZE as u64;
        assert_eq!(
            found,
            [("a/empty", 0), ("a/two.bin", large), ("index.html", 3)]
        );

        let next = publish(&mut store, &secret, Some(&envelope), files("two"), "", NOW);
        let (second, record) = next.expect("published");
        assert_eq!((record.seq, record.previous), (2, Some(envelope.id())));
        assert!(verify_chain(&[envelope, second], NOW).is_ok());

        let wrong = vec![("../a".to_owned(), Vec::new())];
        let result = publish(&mut store, &secret, None, wrong, "", NOW);
        assert_eq!(code(result), NetworkCode::SitePathInvalid);
    }
}
