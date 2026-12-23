// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What the daemon does with sites besides asking the node: the work on files,
//! the list of what is under way, and what the control socket is told.
//!
//! Splitting files into blobs, the format of a version, signatures and
//! packages are the core's ([`TreeBuilder`], [`tur_network::site`],
//! [`package`]). Walking a directory is written again here with the rules of
//! the command line of the core, because the core does not offer it to
//! others: symbolic links are refused, hidden files are published, and the
//! state directory with its keys never is. What is special about sealed sites
//! is in [`crate::sealed`].
//!
//! # Where the work is done
//!
//! Reading a directory of some hundred megabytes takes far longer than a
//! person waits for an answer. So [`publish_files`], [`seal_files`],
//! [`export`] and [`import`] run in threads of their own, on a store handle of
//! their own ([`crate::store`]), and touch neither the node nor its state. The
//! daemon gets a [`Finished`] over a channel. Only then, in one short step, does it
//! sign the version and hand it to the node.
//!
//! The one long part of that step is that the node looks at every blob of the
//! new version, by its size and not by its content.
//!
//! # What the node does not know
//!
//! The core has no command to note a site that was created or a name for one:
//! its own command line writes them to the site book in the state directory. A
//! running node would overwrite that with its own book. [`Notes`] keeps what
//! was added here and adds it to the book whenever that is written. After a
//! restart the node has read it from there.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tur_network::blobstore::{BlobStore, Pin, PinReason, Pins};
use tur_network::content::{MAX_TREE_ENTRIES, validate_path};
use tur_network::envelope::Envelope;
use tur_network::files::write_atomic;
use tur_network::package;
use tur_network::seal::Generation;
use tur_network::sealed::{SealedBuilder, SealedContent};
use tur_network::sealkeys::SealedKeys;
use tur_network::site::{
    SiteBook, SiteRecord, SiteSecret, TreeBuilder, load_site_key, site_key_path,
};
use tur_network::{ContentId, NetworkCode, NetworkError, NodeId, SiteId, StateFile};

use crate::control::{
    MAX_OPERATIONS, Operation, Pinned, Progress, Reason, Site, Sites, Store, Work,
};
use crate::errors::{Failure, ShellCode};
use crate::log::now_ms;
use crate::sealed::{self, Sealing};
use crate::store::Hold;

/// How much work on files is done at the same time.
pub const MAX_WORK: usize = 4;

// ----- What was added to the site book ----------------------------------

/// Sites that were created and names that were given while the daemon runs.
#[derive(Debug, Clone, Default)]
pub struct Notes {
    created: BTreeMap<SiteId, String>,
    names: Vec<(String, SiteId)>,
}

impl Notes {
    /// Notes a site that was created here, with its title and its name.
    ///
    /// # Errors
    ///
    /// Those of `SiteBook::set_name`, if the name cannot be used.
    pub fn add(
        &mut self,
        book: &SiteBook,
        site: SiteId,
        title: &str,
        name: &str,
    ) -> Result<(), NetworkError> {
        self.merged(book).into_owned().set_name(name, site)?;
        self.created.insert(site, title.to_owned());
        self.names.push((name.to_owned(), site));
        Ok(())
    }

    /// Forgets a site that [`Notes::add`] has noted.
    pub fn remove(&mut self, site: &SiteId) {
        self.created.remove(site);
        self.names.retain(|(_, named)| named != site);
    }

    /// The book of the node together with what was noted.
    pub fn merged<'a>(&self, book: &'a SiteBook) -> Cow<'a, SiteBook> {
        if self.created.is_empty() && self.names.is_empty() {
            return Cow::Borrowed(book);
        }
        let mut merged = book.clone();
        for (site, title) in &self.created {
            merged.created(*site, title);
        }
        for (name, site) in &self.names {
            // It was free when it was noted, and the node gives no names.
            let _ = merged.set_name(name, *site);
        }
        Cow::Owned(merged)
    }
}

/// Writes a site book to the state directory.
///
/// # Errors
///
/// `NetworkCode::StateUnwritable`.
pub fn save_book(book: &SiteBook, directory: &Path) -> Result<(), Failure> {
    let path = directory.join(StateFile::Sites.as_str());
    Ok(write_atomic(&path, &book.to_json()?)?)
}

/// The secret key of a site of this computer.
///
/// # Errors
///
/// `NetworkCode::SiteKeyMissing` if the site is not one of this computer, and
/// the other codes of `load_site_key`.
pub fn key_of(directory: &Path, site: &SiteId) -> Result<SiteSecret, Failure> {
    let path = site_key_path(directory, site);
    let secret = load_site_key(&path)?;
    if secret.site_id() != *site {
        return Err(NetworkError::new(
            NetworkCode::SiteKeyFormat,
            format!("{} holds the key of another site", path.display()),
        )
        .into());
    }
    Ok(secret)
}

/// The title of the next version of a site if the person gives no other one.
pub fn present_title(book: &SiteBook, site: &SiteId) -> String {
    book.newest(site)
        .map(|(record, _)| record.title.as_str())
        .or_else(|| book.created_title(site))
        .unwrap_or_default()
        .to_owned()
}

/// A path as a request has it.
///
/// # Errors
///
/// [`ShellCode::RequestInvalid`] if it is not absolute.
pub fn absolute(path: &str) -> Result<PathBuf, Failure> {
    let path = PathBuf::from(path);
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(Failure::new(
            ShellCode::RequestInvalid,
            "the path of a directory has to be absolute",
        ))
    }
}

// ----- What is under way ------------------------------------------------

/// How far a publication is, written by its thread.
#[derive(Debug, Default)]
pub struct Meter {
    files: AtomicU64,
    bytes: AtomicU64,
    total: AtomicU64,
}

impl Meter {
    /// Begins again, because all of it is done again.
    pub fn reset(&self) {
        self.files.store(0, Ordering::Relaxed);
        self.bytes.store(0, Ordering::Relaxed);
    }
}

/// Where the numbers of a running operation come from.
#[derive(Debug, Clone)]
pub enum Source {
    /// From the thread that publishes.
    Meter(Arc<Meter>),
    /// From what the node has stored since this many bytes.
    Stored(u64),
    /// There are none.
    Nothing,
}

#[derive(Debug)]
struct Entry {
    operation: Operation,
    source: Source,
}

/// The work that takes a while: what is under way, and what has ended lately.
#[derive(Debug, Default)]
pub struct Operations {
    entries: VecDeque<Entry>,
    last: u64,
}

impl Operations {
    /// Begins one. If there are too many, the oldest that has ended is
    /// forgotten.
    pub fn begin(&mut self, kind: Work, site: Option<SiteId>, source: Source) -> u64 {
        if self.entries.len() >= MAX_OPERATIONS {
            let ended = |entry: &Entry| entry.operation.state != Progress::Running;
            if let Some(position) = self.entries.iter().position(ended) {
                self.entries.remove(position);
            }
        }
        self.last += 1;
        let operation = Operation {
            id: self.last,
            kind,
            site,
            state: Progress::Running,
            code: None,
            message: None,
            version: None,
            files: 0,
            bytes: 0,
            total_bytes: None,
            started_ms: now_ms(),
            ended_ms: None,
        };
        self.entries.push_back(Entry { operation, source });
        self.last
    }

    /// Forgets one that did not begin after all.
    pub fn cancel(&mut self, id: u64) {
        self.entries.retain(|entry| entry.operation.id != id);
    }

    /// Ends one that is running. Returns it as it is then, or `None` if it is
    /// not running.
    pub fn end(
        &mut self,
        id: u64,
        site: Option<SiteId>,
        result: Result<u64, Failure>,
        stored: u64,
    ) -> Option<Operation> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.operation.id == id)?;
        if entry.operation.state != Progress::Running {
            return None;
        }
        let mut operation = entry.now(stored);
        operation.site = site.or(operation.site);
        operation.ended_ms = Some(now_ms());
        match result {
            Ok(version) => {
                operation.state = Progress::Done;
                operation.version = Some(version);
            }
            Err(failure) => {
                operation.state = Progress::Failed;
                operation.code = Some(failure.code);
                operation.message = Some(failure.message);
            }
        }
        entry.source = Source::Nothing;
        entry.operation = operation.clone();
        Some(operation)
    }

    /// The one of this kind that is running for a site.
    pub fn running(&self, kind: Work, site: &SiteId) -> Option<u64> {
        self.entries
            .iter()
            .map(|entry| &entry.operation)
            .find(|operation| {
                operation.state == Progress::Running
                    && operation.kind == kind
                    && operation.site == Some(*site)
            })
            .map(|operation| operation.id)
    }

    /// Those that are running, with their sites.
    pub fn all_running(&self, kind: Work) -> Vec<(u64, Option<SiteId>)> {
        self.entries
            .iter()
            .map(|entry| &entry.operation)
            .filter(|operation| operation.state == Progress::Running && operation.kind == kind)
            .map(|operation| (operation.id, operation.site))
            .collect()
    }

    /// How many are running.
    pub fn count_running(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.operation.state == Progress::Running)
            .count()
    }

    /// How many work on files.
    pub fn count_work(&self) -> usize {
        self.entries
            .iter()
            .map(|entry| &entry.operation)
            .filter(|operation| {
                operation.state == Progress::Running && operation.kind != Work::Fetch
            })
            .count()
    }

    /// One of them, as it is now.
    pub fn get(&self, id: u64, stored: u64) -> Option<Operation> {
        self.entries
            .iter()
            .find(|entry| entry.operation.id == id)
            .map(|entry| entry.now(stored))
    }

    /// All of them, or those of one site, the oldest first. `stored` is what
    /// the node has stored until now.
    pub fn list(&self, site: Option<&SiteId>, stored: u64) -> Vec<Operation> {
        self.entries
            .iter()
            .filter(|entry| site.is_none_or(|site| entry.operation.site == Some(*site)))
            .map(|entry| entry.now(stored))
            .collect()
    }
}

impl Entry {
    fn now(&self, stored: u64) -> Operation {
        let mut operation = self.operation.clone();
        match &self.source {
            Source::Meter(meter) => {
                operation.files = meter.files.load(Ordering::Relaxed);
                operation.bytes = meter.bytes.load(Ordering::Relaxed);
                operation.total_bytes = Some(meter.total.load(Ordering::Relaxed));
            }
            Source::Stored(before) => operation.bytes = stored.saturating_sub(*before),
            Source::Nothing => {}
        }
        operation
    }
}

/// What a thread has done.
#[derive(Debug)]
pub struct Finished {
    /// The number of the operation.
    pub operation: u64,
    /// The result.
    pub result: Result<Outcome, Failure>,
}

/// The result of work on files.
#[derive(Debug)]
pub enum Outcome {
    /// The files of a site are stored. They are not signed yet.
    Stored {
        /// The site.
        site: SiteId,
        /// The tree manifest.
        root: ContentId,
        /// The new title, if the person gave one.
        title: Option<String>,
        /// Keeps the blobs until the node has pinned them.
        hold: Arc<Hold>,
    },
    /// The files of a sealed site are sealed and stored. They are not signed
    /// yet.
    Sealed {
        /// What was asked for.
        job: Sealing,
        /// What the keys of the chunks were made with.
        generation: Generation,
        /// What is to be signed.
        content: SealedContent,
        /// Keeps the blobs until the node has pinned them.
        hold: Arc<Hold>,
    },
    /// A site was written to a directory.
    Exported(SiteRecord),
    /// The files of a sealed site were written to a directory.
    Opened(SiteRecord),
    /// A package was verified, and its blobs are stored.
    Imported {
        /// The package.
        package: Package,
        /// The person wants it even if that gives up a version that can be
        /// read for one that cannot.
        replace_readable: bool,
        /// Keeps the blobs until the node has pinned them.
        hold: Arc<Hold>,
    },
}

// ----- Work on files ----------------------------------------------------

/// Counts what is read through it.
struct Metered<'a, R> {
    source: R,
    meter: &'a Meter,
}

impl<R: Read> Read for Metered<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.source.read(buffer)?;
        self.meter.bytes.fetch_add(count as u64, Ordering::Relaxed);
        Ok(count)
    }
}

/// Stores every file below a directory and returns the tree manifest. `state`
/// is the state directory, which is never published.
///
/// # Errors
///
/// `NetworkCode::{SiteSourceUnreadable, SitePathInvalid, SiteTooLarge,
/// FileTooLarge}` and those of the store.
pub fn publish_files(
    source: &Path,
    state: &Path,
    store: &mut dyn BlobStore,
    meter: &Meter,
) -> Result<ContentId, NetworkError> {
    let mut builder = TreeBuilder::default();
    for_each_file(source, state, meter, |path, content| {
        builder.add_file(store, path, content)
    })?;
    builder.finish(store)
}

/// Seals every file below a directory and stores what comes of it. Nothing
/// that can be read is stored. `state` is the state directory, as in
/// [`publish_files`].
///
/// # Errors
///
/// Those of [`publish_files`].
pub fn seal_files(
    source: &Path,
    state: &Path,
    mut builder: SealedBuilder,
    store: &mut dyn BlobStore,
    meter: &Meter,
) -> Result<SealedContent, NetworkError> {
    for_each_file(source, state, meter, |path, content| {
        builder.add_file(store, path, content)
    })?;
    builder.finish(store)
}

/// Opens every file below a directory, in the order of their paths, and counts
/// what is read of them.
fn for_each_file(
    source: &Path,
    state: &Path,
    meter: &Meter,
    mut add: impl FnMut(&str, &mut dyn Read) -> Result<(), NetworkError>,
) -> Result<(), NetworkError> {
    let files = files_below(source, state)?;
    let total: u64 = files.iter().map(|file| file.size).sum();
    meter.total.store(total, Ordering::Relaxed);
    for file in &files {
        let opened = File::open(&file.path).map_err(|error| unreadable(&file.path, &error))?;
        let mut metered = Metered {
            source: opened,
            meter,
        };
        add(&file.in_site, &mut metered)?;
        meter.files.fetch_add(1, Ordering::Relaxed);
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Found {
    in_site: String,
    path: PathBuf,
    size: u64,
}

fn unreadable(path: &Path, error: &io::Error) -> NetworkError {
    NetworkError::new(
        NetworkCode::SiteSourceUnreadable,
        format!("cannot read {}: {error}", path.display()),
    )
}

fn path_refused(path: &Path, reason: &str) -> NetworkError {
    NetworkError::new(
        NetworkCode::SitePathInvalid,
        format!("{}: {reason}", path.display()),
    )
}

/// Every file below a directory, in the order of the paths in the site.
fn files_below(source: &Path, state: &Path) -> Result<Vec<Found>, NetworkError> {
    let root = fs::canonicalize(source).map_err(|error| unreadable(source, &error))?;
    let state = fs::canonicalize(state).map_err(|error| unreadable(state, &error))?;
    // Neither the state directory nor one in it or above it: there are keys.
    if state.starts_with(&root) || root.starts_with(&state) {
        return Err(path_refused(
            source,
            "this is, holds or is in the state directory with the secret keys",
        ));
    }
    let mut files: Vec<Found> = Vec::new();
    add_files(&root, "", &mut files)?;
    files.sort();
    Ok(files)
}

fn add_files(directory: &Path, prefix: &str, files: &mut Vec<Found>) -> Result<(), NetworkError> {
    let entries = fs::read_dir(directory).map_err(|error| unreadable(directory, &error))?;
    for entry in entries {
        let entry = entry.map_err(|error| unreadable(directory, &error))?;
        let path = entry.path();
        let Ok(name) = entry.file_name().into_string() else {
            return Err(path_refused(&path, "the name is not UTF-8"));
        };
        let in_site = format!("{prefix}{name}");
        // Checked for directories as well, which bounds how deep this goes.
        validate_path(&in_site)?;
        // Of the entry itself: a symbolic link is not followed.
        let metadata = entry
            .metadata()
            .map_err(|error| unreadable(&path, &error))?;
        if metadata.is_dir() {
            add_files(&path, &format!("{in_site}/"), files)?;
        } else if metadata.is_file() {
            if files.len() >= MAX_TREE_ENTRIES {
                return Err(NetworkError::new(
                    NetworkCode::SiteTooLarge,
                    format!("there are more than {MAX_TREE_ENTRIES} files"),
                ));
            }
            files.push(Found {
                in_site,
                path,
                size: metadata.len(),
            });
        } else if metadata.is_symlink() {
            return Err(path_refused(&path, "this is a symbolic link"));
        } else {
            return Err(path_refused(&path, "this is not a regular file"));
        }
    }
    Ok(())
}

/// Writes the newest version of a site to a new or empty directory.
///
/// # Errors
///
/// Those of `package::export`.
pub fn export(
    store: &dyn BlobStore,
    book: &SiteBook,
    site: &SiteId,
    directory: &Path,
) -> Result<SiteRecord, NetworkError> {
    package::export(store, book, site, directory)
}

/// A site from a package. Everything in it is verified, and its blobs are
/// stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// The newest record in it.
    pub record: SiteRecord,
    /// The records that are known now, oldest first.
    pub chain: Vec<Envelope>,
}

/// What a package is compared with: copies of what the node has.
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// The records.
    pub book: SiteBook,
    /// Which versions are kept.
    pub pins: Pins,
    /// The read keys.
    pub keys: SealedKeys,
}

/// Verifies a package and stores its blobs. `now` is in Unix seconds. With
/// `replace_readable`, a version of a sealed site that can be read here is
/// given up for one that cannot.
///
/// # Errors
///
/// Those of `package::import`.
pub fn import(
    directory: &Path,
    store: &mut dyn BlobStore,
    known: Known,
    replace_readable: bool,
    now: u64,
) -> Result<Package, NetworkError> {
    // The pin that counts is set in the state of the node, when it is there.
    let Known {
        mut book,
        mut pins,
        keys,
    } = known;
    let record = package::import(
        directory,
        store,
        &mut book,
        &mut pins,
        &keys,
        replace_readable,
        now,
    )?;
    let chain = book.history(&record.site);
    Ok(Package { record, chain })
}

// ----- What a person is told --------------------------------------------

/// A site as `site_list` and `site_status` show it. `sealed` are the sealed
/// sites the node knows ([`sealed::known`]). The title of a sealed site is in
/// no record: it is told here only for a site of this computer.
pub fn describe(
    book: &SiteBook,
    sealed: &BTreeSet<SiteId>,
    site: SiteId,
    directory: &Path,
) -> Site {
    let (newest, envelope) = book.newest(&site).unzip();
    // One that cannot be read is a reason not to publish, and none to hide the
    // site.
    let mark = sealed::Mark::load(directory, &site);
    let by_key = sealed::key_says_sealed(directory, &site);
    let is_sealed = sealed.contains(&site) || !matches!(mark, Ok(None)) || by_key == Ok(true);
    let title = match mark {
        Ok(Some(mark)) => mark.title,
        _ => present_title(book, &site),
    };
    Site {
        site,
        names: book
            .names_of(&site)
            .into_iter()
            .map(str::to_owned)
            .collect(),
        title,
        sealed: is_sealed,
        own: site_key_path(directory, &site).exists(),
        version: newest.map(|record| record.seq),
        record: envelope.map(Envelope::id),
        root: newest.map(|record| record.root),
        published_at: newest.map(|record| record.published_at),
        withdrawn: newest.is_some() && book.current(&site).is_none(),
    }
}

/// Every site of a book.
pub fn describe_all(book: &SiteBook, sealed: &BTreeSet<SiteId>, directory: &Path) -> Sites {
    Sites {
        sites: book
            .sites()
            .map(|site| describe(book, sealed, site, directory))
            .collect(),
    }
}

/// The pins, or those for which `wanted` is true.
pub fn describe_pins(book: &SiteBook, pins: &Pins, wanted: impl Fn(&Pin) -> bool) -> Vec<Pinned> {
    pins.iter()
        .filter(|pin| wanted(pin))
        .map(|pin| {
            let (reason, for_node) = match pin.reason {
                PinReason::Published { .. } => (Reason::Published, None),
                PinReason::Fetched { .. } => (Reason::Fetched, None),
                PinReason::Hosted { for_peer, .. } => (Reason::Hosted, Some(for_peer)),
            };
            let site = pin.reason.site();
            Pinned {
                site,
                root: pin.root,
                reason,
                for_node,
                since: pin.since,
                withdrawn: book.is_withdrawn(&site, &pin.root),
            }
        })
        .collect()
}

/// How many bytes are kept for others. Looks at every blob that is.
///
/// # Errors
///
/// Those of the store.
pub fn hosted_bytes(store: &dyn BlobStore, pins: &Pins) -> Result<u64, NetworkError> {
    let mut peers: Vec<NodeId> = pins
        .iter()
        .filter_map(|pin| match pin.reason {
            PinReason::Hosted { for_peer, .. } => Some(for_peer),
            PinReason::Published { .. } | PinReason::Fetched { .. } => None,
        })
        .collect();
    peers.sort_unstable();
    peers.dedup();
    let mut bytes: u64 = 0;
    for peer in peers {
        let walk = pins.walk_hosted(store, &peer)?;
        bytes = bytes.saturating_add(walk.size(store));
    }
    Ok(bytes)
}

/// How much is stored and why. Looks at every blob.
///
/// # Errors
///
/// Those of the store.
pub fn describe_store(
    store: &dyn BlobStore,
    book: &SiteBook,
    pins: &Pins,
) -> Result<Store, NetworkError> {
    Ok(Store {
        bytes: store.total_bytes()?,
        blobs: store.ids()?.len() as u64,
        hosted_bytes: hosted_bytes(store, pins)?,
        pins: describe_pins(book, pins, |_| true),
    })
}

/// A site the gateway may show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Readable {
    /// The tree manifest of the newest version.
    pub root: ContentId,
    /// The number of that version.
    pub seq: u64,
    /// The identifier of its signed record.
    pub record: ContentId,
    /// The last number that was withdrawn; zero if none was.
    pub withdrawn: u64,
    /// The signed records that are held, oldest first. A name can show one of
    /// them instead of the newest. Its content may be gone.
    pub records: Vec<Envelope>,
}

impl Readable {
    /// The tree manifest of the version with this number and this record, as
    /// [`Readable::signed`] finds it.
    pub fn version(&self, seq: u64, record: &ContentId, now: u64) -> Option<ContentId> {
        self.signed(seq, record, now).map(|record| record.root)
    }

    /// The record of the version with this number and this identifier of its
    /// record, if it is here and was not withdrawn. Whether the content is here
    /// is for the store to say.
    pub fn signed(&self, seq: u64, record: &ContentId, now: u64) -> Option<SiteRecord> {
        if seq <= self.withdrawn {
            return None;
        }
        let envelope = self.records.iter().rev().find(|one| one.id() == *record)?;
        let record = SiteRecord::open(envelope, now).ok()?;
        (record.seq == seq).then_some(record)
    }
}

/// What the gateway may show: the newest version of each site that the person
/// published, fetched or imported here and that was not withdrawn. The node
/// pins a version only when all of it is here. What is kept only for others
/// is not among it.
///
/// A sealed site is never among it, whether this computer has its key or not:
/// the gateway answers as for a site that is not here. Every user and every
/// program of the computer can read what the gateway serves, and a sealed site
/// was sealed against exactly those
/// (`docs/architecture/tur-network-private-data.md`, section 7.6). Both the
/// pin and the record are asked, so that one wrong mark is not enough.
pub fn browsable(book: &SiteBook, pins: &Pins) -> BTreeMap<SiteId, Readable> {
    pins.iter()
        .filter(|pin| !pin.sealed && !matches!(pin.reason, PinReason::Hosted { .. }))
        .filter_map(|pin| {
            let site = pin.reason.site();
            let (record, envelope) = book.current(&site)?;
            let readable = || Readable {
                root: pin.root,
                seq: record.seq,
                record: envelope.id(),
                withdrawn: book.withdrawn_up_to(&site),
                records: book.history(&site),
            };
            let is_open = record.sealed.is_none();
            (is_open && record.root == pin.root).then(|| (site, readable()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use tur_network::blobstore::MemoryStore;
    use tur_network::content::TreeManifest;
    use tur_network::site::{SiteWithdrawal, sign_version};

    use super::*;
    use crate::testing::Scratch;

    const NOW: u64 = 1_800_000_000;

    fn secret(number: u8) -> SiteSecret {
        SiteSecret::from_seed([number; 32])
    }

    /// Signs a version with this one file and pins it for a reason.
    fn version(
        number: u8,
        text: &str,
        reason: PinReason,
        book: &mut SiteBook,
        pins: &mut Pins,
        store: &mut MemoryStore,
    ) -> ContentId {
        let mut builder = TreeBuilder::default();
        builder
            .add_bytes(store, "index.html", text.as_bytes())
            .expect("stored");
        let root = builder.finish(store).expect("stored");
        let site = secret(number).site_id();
        let previous = book.newest(&site).map(|(_, envelope)| envelope.clone());
        let (envelope, _) =
            sign_version(&secret(number), previous.as_ref(), root, "", NOW).expect("signed");
        book.insert(&envelope, NOW).expect("accepted");
        pins.replace(Pin {
            root,
            reason,
            since: NOW,
            sealed: false,
        });
        root
    }

    #[test]
    fn a_directory_becomes_a_tree_and_the_meter_counts() {
        let scratch = Scratch::new("sites-publish");
        let state = scratch.path().join("state");
        let source = scratch.path().join("source");
        fs::create_dir_all(source.join("sub")).expect("created");
        fs::create_dir(&state).expect("created");
        fs::write(source.join("index.html"), b"hello").expect("written");
        fs::write(source.join("sub/.hidden"), b"too").expect("written");
        let mut store = MemoryStore::new();
        let meter = Meter::default();
        let root = publish_files(&source, &state, &mut store, &meter).expect("stored");
        let bytes = store.get(&root).expect("read").expect("there");
        let tree = TreeManifest::from_bytes(&bytes).expect("a tree");
        let paths: Vec<&str> = tree
            .entries
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        assert_eq!(paths, ["index.html", "sub/.hidden"]);
        assert_eq!(meter.files.load(Ordering::Relaxed), 2);
        assert_eq!(meter.bytes.load(Ordering::Relaxed), 8);
        assert_eq!(meter.total.load(Ordering::Relaxed), 8);
    }

    #[test]
    fn links_and_the_state_directory_are_not_published() {
        let scratch = Scratch::new("sites-refused");
        let state = scratch.path().join("state");
        let source = scratch.path().join("source");
        fs::create_dir_all(state.join("sites")).expect("created");
        fs::create_dir(&source).expect("created");
        let refusal = |directory: &Path| files_below(directory, &state).expect_err("refused").code;
        let above = scratch.path().to_path_buf();
        for directory in [above, state.clone(), state.join("sites")] {
            assert_eq!(refusal(&directory), NetworkCode::SitePathInvalid);
        }
        let absent = scratch.path().join("absent");
        assert_eq!(refusal(&absent), NetworkCode::SiteSourceUnreadable);
        assert_eq!(files_below(&source, &state), Ok(Vec::new()));
        symlink(&state, source.join("link")).expect("linked");
        assert_eq!(refusal(&source), NetworkCode::SitePathInvalid);
    }

    #[test]
    fn a_created_site_is_in_the_book_that_is_written() {
        let scratch = Scratch::new("sites-notes");
        let site = secret(1).site_id();
        let book = SiteBook::default();
        let mut notes = Notes::default();
        assert_eq!(*notes.merged(&book), book);
        notes.add(&book, site, "Title", "garden").expect("noted");
        let other = secret(2).site_id();
        let taken = notes.add(&book, other, "", "garden");
        assert_eq!(taken.map_err(|e| e.code), Err(NetworkCode::SiteNameTaken));
        let wrong = notes.add(&book, other, "", "No Name");
        assert_eq!(wrong.map_err(|e| e.code), Err(NetworkCode::SiteNameInvalid));

        save_book(&notes.merged(&book), scratch.path()).expect("written");
        let path = scratch.path().join(StateFile::Sites.as_str());
        let text = fs::read_to_string(path).expect("read");
        let read = SiteBook::from_json(&text).expect("a book");
        assert_eq!(read.resolve("garden"), Ok(site));
        assert_eq!(read.created_title(&site), Some("Title"));
        assert_eq!(read.sites().count(), 1);
        assert_eq!(present_title(&read, &site), "Title");

        notes.remove(&site);
        assert_eq!(*notes.merged(&book), book);
    }

    #[test]
    fn operations_end_once_and_the_oldest_are_forgotten() {
        let mut operations = Operations::default();
        let site = secret(1).site_id();
        let first = operations.begin(Work::Fetch, Some(site), Source::Stored(100));
        assert_eq!(operations.running(Work::Fetch, &site), Some(first));
        assert_eq!(operations.running(Work::Publish, &site), None);
        assert_eq!(operations.get(first, 350).map(|o| o.bytes), Some(250));
        assert_eq!(operations.count_running(), 1);
        assert_eq!(operations.count_work(), 0);
        let ended = operations.end(first, None, Ok(7), 400).expect("ended");
        assert_eq!(ended.state, Progress::Done);
        assert_eq!(ended.version, Some(7));
        assert_eq!(ended.bytes, 300);
        assert_eq!(ended.site, Some(site));
        // It does not change any more.
        assert_eq!(operations.end(first, None, Ok(8), 500), None);
        assert_eq!(operations.get(first, 900), Some(ended));

        let running = operations.begin(Work::Import, None, Source::Nothing);
        for _ in 0..MAX_OPERATIONS {
            let id = operations.begin(Work::Export, Some(site), Source::Nothing);
            let failure = Failure::from(NetworkCode::BlobMissing);
            operations.end(id, None, Err(failure), 0);
        }
        assert_eq!(operations.list(None, 0).len(), MAX_OPERATIONS);
        assert!(operations.get(first, 0).is_none());
        assert_eq!(operations.all_running(Work::Import), [(running, None)]);
        assert_eq!(operations.count_work(), 1);
        assert_eq!(operations.list(Some(&site), 0).len(), MAX_OPERATIONS - 1);
    }

    #[test]
    fn a_package_is_verified_on_a_copy_of_the_book() {
        let scratch = Scratch::new("sites-package");
        let directory = scratch.path().join("package");
        let site = secret(1).site_id();
        let mut store = MemoryStore::new();
        let (mut book, mut pins) = (SiteBook::default(), Pins::default());
        let reason = PinReason::Published { site };
        version(1, "one", reason, &mut book, &mut pins, &mut store);
        let root = version(1, "two", reason, &mut book, &mut pins, &mut store);
        let exported = export(&store, &book, &site, &directory).expect("exported");
        let mut other = MemoryStore::new();
        let known = Known::default();
        let package = import(&directory, &mut other, known, false, NOW).expect("taken");
        assert_eq!(package.record, exported);
        assert_eq!(package.record.root, root);
        assert_eq!(package.chain, book.history(&site));
        assert!(other.has(&root));
    }

    #[test]
    fn a_sealed_site_is_not_among_what_the_gateway_shows() {
        let mut store = MemoryStore::new();
        let (mut book, mut pins) = (SiteBook::default(), Pins::default());
        let site = secret(1).site_id();
        let reason = PinReason::Fetched { site };
        let root = version(1, "text", reason, &mut book, &mut pins, &mut store);
        assert!(browsable(&book, &pins).contains_key(&site));
        // The same pin with the mark that the pin of a sealed version has.
        pins.replace(Pin {
            root,
            reason,
            since: NOW,
            sealed: true,
        });
        assert!(browsable(&book, &pins).is_empty());
    }

    #[test]
    fn only_the_persons_own_current_sites_can_be_browsed() {
        let mut store = MemoryStore::new();
        let (mut book, mut pins) = (SiteBook::default(), Pins::default());
        let site = |number: u8| secret(number).site_id();
        let for_peer = NodeId::from_bytes([9; 32]);
        let mut add = |number: u8, text: &str, reason: PinReason| {
            version(number, text, reason, &mut book, &mut pins, &mut store)
        };
        let published = PinReason::Published { site: site(1) };
        add(1, "old", published);
        let newest = add(1, "new", published);
        let fetched = add(2, "fetched", PinReason::Fetched { site: site(2) });
        add(3, "withdrawn", PinReason::Fetched { site: site(3) });
        let hosted = PinReason::Hosted {
            site: site(4),
            for_peer,
        };
        add(4, "hosted", hosted);
        let withdrawal = SiteWithdrawal::sign(&secret(3), 1, NOW).expect("signed");
        book.withdraw(&withdrawal, NOW).expect("withdrawn");

        let expected = BTreeMap::from([(site(1), newest), (site(2), fetched)]);
        let readable = browsable(&book, &pins);
        let roots: BTreeMap<SiteId, ContentId> = readable
            .iter()
            .map(|(site, readable)| (*site, readable.root))
            .collect();
        assert_eq!(roots, expected);

        // An older version is found by its number and its record together.
        let first = &readable[&site(1)];
        let records = book.history(&site(1));
        assert_eq!((first.seq, first.record), (2, records[1].id()));
        let nowhere = Path::new("/nowhere");
        let described = describe(&book, &BTreeSet::new(), site(1), nowhere);
        assert!(!described.sealed);
        assert_eq!(described.version, Some(2));
        assert_eq!(described.record, Some(records[1].id()));
        assert_eq!(first.version(2, &records[1].id(), NOW), Some(newest));
        assert!(first.version(1, &records[0].id(), NOW).is_some());
        assert_eq!(first.version(1, &records[1].id(), NOW), None);
        assert_eq!(first.version(3, &newest, NOW), None);
        let withdrawn = Readable {
            withdrawn: 1,
            ..first.clone()
        };
        assert_eq!(withdrawn.version(1, &records[0].id(), NOW), None);
        assert!(withdrawn.version(2, &records[1].id(), NOW).is_some());
        let shown = describe_store(&store, &book, &pins).expect("read");
        assert_eq!(shown.pins.len(), 4);
        assert_eq!(shown.pins.iter().filter(|pin| pin.withdrawn).count(), 1);
        assert!(shown.hosted_bytes > 0 && shown.hosted_bytes < shown.bytes);
    }

    #[test]
    fn a_path_in_a_request_is_absolute() {
        assert_eq!(absolute("/a b"), Ok(PathBuf::from("/a b")));
        for path in ["", "a", "./a", "../a", "~/a"] {
            assert!(absolute(path).is_err(), "{path}");
        }
    }
}
