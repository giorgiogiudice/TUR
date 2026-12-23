// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Where blobs are kept, and which of them are kept.
//!
//! A [`BlobStore`] holds blobs by their identifiers. It verifies what it
//! reads: a blob whose bytes do not match its identifier any more counts as
//! absent and is named by [`BlobStore::corrupted`].
//!
//! [`Pins`] say why something is kept. Each pin names the root of a version of
//! a site, and everything reachable from it stays; [`collect_garbage`] deletes
//! the rest. The root of an open site is its tree manifest, and that of a sealed
//! one a [`crate::sealed::SealedRoot`]. The pin says which, and nothing guesses
//! from the bytes. What a sealed root reaches is found without a key.
//!
//! # What deleting can do, and what it cannot
//!
//! Deleting a blob deletes the copy of **this computer**. Another node that
//! has a copy keeps it until it unpins it. Nodes that host a site for its
//! publisher are asked to do so by a signed withdrawal
//! ([`crate::site::SiteWithdrawal`]), and an honest node does; nobody can make
//! another computer delete public content that it has copied already.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::SCHEMA_VERSION;
use crate::codes::{NetworkCode, NetworkError};
use crate::content::{ContentId, FileManifest, MAX_BLOB, TreeManifest};
use crate::files::{check_header, from_document, to_document, write_atomic_bytes};
use crate::identity::NodeId;
use crate::sealed::{SealedList, SealedRoot};
use crate::site::{SiteId, SiteRecord};

/// The name of the directory of a [`DirStore`] in the state directory.
pub const BLOB_DIRECTORY: &str = "blobs";

/// The `kind` of the file that holds the pins.
pub const PINS_KIND: &str = "tur-network-pins";

/// Holds blobs by their identifiers.
///
/// Every method finishes its work before it returns. A store belongs to one
/// node and can move to another thread with it.
pub trait BlobStore: fmt::Debug + Send {
    /// Whether the blob is there, as far as is known without reading it.
    fn has(&self, id: &ContentId) -> bool;

    /// The bytes of a blob. `None` if it is not there or its bytes do not
    /// match its identifier; the latter is remembered for
    /// [`BlobStore::corrupted`].
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`] if it cannot be read.
    fn get(&self, id: &ContentId) -> Result<Option<Vec<u8>>, NetworkError>;

    /// Stores a blob and returns its identifier. Storing one that is there
    /// changes nothing, and storing one that was damaged repairs it.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::BlobTooLarge`] above [`MAX_BLOB`], and
    /// [`NetworkCode::StateUnwritable`].
    fn put(&mut self, bytes: &[u8]) -> Result<ContentId, NetworkError>;

    /// Deletes a blob. Deleting one that is not there does no harm.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnwritable`].
    fn delete(&mut self, id: &ContentId) -> Result<(), NetworkError>;

    /// The size of a blob in bytes, damaged ones included.
    fn size_of(&self, id: &ContentId) -> Option<u64>;

    /// Every blob, damaged ones included, in the order of the identifiers.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`].
    fn ids(&self) -> Result<Vec<ContentId>, NetworkError>;

    /// The size of everything, in bytes.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`].
    fn total_bytes(&self) -> Result<u64, NetworkError> {
        let mut total: u64 = 0;
        for id in self.ids()? {
            total = total.saturating_add(self.size_of(&id).unwrap_or(0));
        }
        Ok(total)
    }

    /// The blobs that were found damaged since the store was opened and have
    /// not been stored again.
    fn corrupted(&self) -> Vec<ContentId>;
}

fn check_blob_size(bytes: &[u8]) -> Result<(), NetworkError> {
    if bytes.len() > MAX_BLOB {
        return Err(NetworkError::new(
            NetworkCode::BlobTooLarge,
            format!("a blob has {} bytes, the limit is {MAX_BLOB}", bytes.len()),
        ));
    }
    Ok(())
}

/// A store in memory.
#[derive(Debug, Clone, Default)]
pub struct MemoryStore {
    blobs: BTreeMap<ContentId, Vec<u8>>,
    corrupted: RefCell<BTreeSet<ContentId>>,
}

impl MemoryStore {
    /// An empty store.
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }

    /// Damages a blob, as a failing disk would. For tests.
    pub fn damage(&mut self, id: &ContentId) {
        if let Some(bytes) = self.blobs.get_mut(id) {
            match bytes.first_mut() {
                Some(byte) => *byte ^= 1,
                None => bytes.push(0),
            }
        }
    }
}

impl BlobStore for MemoryStore {
    fn has(&self, id: &ContentId) -> bool {
        self.blobs.contains_key(id) && !self.corrupted.borrow().contains(id)
    }

    fn get(&self, id: &ContentId) -> Result<Option<Vec<u8>>, NetworkError> {
        let Some(bytes) = self.blobs.get(id) else {
            return Ok(None);
        };
        if ContentId::of(bytes) != *id {
            self.corrupted.borrow_mut().insert(*id);
            return Ok(None);
        }
        Ok(Some(bytes.clone()))
    }

    fn put(&mut self, bytes: &[u8]) -> Result<ContentId, NetworkError> {
        check_blob_size(bytes)?;
        let id = ContentId::of(bytes);
        self.blobs.insert(id, bytes.to_vec());
        self.corrupted.borrow_mut().remove(&id);
        Ok(id)
    }

    fn delete(&mut self, id: &ContentId) -> Result<(), NetworkError> {
        self.blobs.remove(id);
        self.corrupted.borrow_mut().remove(id);
        Ok(())
    }

    fn size_of(&self, id: &ContentId) -> Option<u64> {
        self.blobs.get(id).map(|bytes| bytes.len() as u64)
    }

    fn ids(&self) -> Result<Vec<ContentId>, NetworkError> {
        Ok(self.blobs.keys().copied().collect())
    }

    fn corrupted(&self) -> Vec<ContentId> {
        self.corrupted.borrow().iter().copied().collect()
    }
}

/// A store in a directory.
///
/// The blob `b…` is the file `blobs/<two characters>/<whole identifier>`. The
/// two characters are the third and fourth of the identifier's base32 text:
/// the first two hold the algorithm byte and are almost always the same.
///
/// Files have mode 0600 and directories 0700, and a file is written as a
/// whole or not at all. Anything in the directory that is not a regular file
/// with exactly the name of a blob, in the right place, is not looked at.
#[derive(Debug)]
pub struct DirStore {
    root: PathBuf,
    corrupted: RefCell<BTreeSet<ContentId>>,
}

impl DirStore {
    /// The store in the directory `blobs` of this directory. Nothing is
    /// created before something is stored.
    pub fn new(directory: &Path) -> DirStore {
        DirStore {
            root: directory.join(BLOB_DIRECTORY),
            corrupted: RefCell::new(BTreeSet::new()),
        }
    }

    fn path(&self, id: &ContentId) -> PathBuf {
        let name = id.to_string();
        self.root.join(group_of(&name)).join(name)
    }

    /// The size of the file of a blob. A symbolic link is no blob.
    fn file_size(&self, id: &ContentId) -> Option<u64> {
        fs::symlink_metadata(self.path(id))
            .ok()
            .filter(|metadata| metadata.is_file())
            .map(|metadata| metadata.len())
    }

    fn damaged(&self, id: &ContentId) {
        self.corrupted.borrow_mut().insert(*id);
    }
}

/// The directory for the blob with this name, which is ASCII and 54 long.
fn group_of(name: &str) -> &str {
    &name[3..5]
}

/// The names in a directory, or none if there is no such directory.
fn names_in(directory: &Path) -> Result<Vec<String>, NetworkError> {
    let unreadable = |error: &io::Error| {
        NetworkError::new(
            NetworkCode::StateUnreadable,
            format!("cannot read {}: {error}", directory.display()),
        )
    };
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(Vec::new());
        }
        Err(error) => return Err(unreadable(&error)),
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| unreadable(&error))?;
        // A name that is not UTF-8 is not the name of a blob.
        if let Ok(name) = entry.file_name().into_string() {
            names.push(name);
        }
    }
    Ok(names)
}

impl BlobStore for DirStore {
    fn has(&self, id: &ContentId) -> bool {
        self.file_size(id).is_some() && !self.corrupted.borrow().contains(id)
    }

    fn get(&self, id: &ContentId) -> Result<Option<Vec<u8>>, NetworkError> {
        let Some(size) = self.file_size(id) else {
            return Ok(None);
        };
        if size > MAX_BLOB as u64 {
            self.damaged(id);
            return Ok(None);
        }
        let path = self.path(id);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(NetworkError::new(
                    NetworkCode::StateUnreadable,
                    format!("cannot read {}: {error}", path.display()),
                ));
            }
        };
        if ContentId::of(&bytes) != *id {
            self.damaged(id);
            return Ok(None);
        }
        Ok(Some(bytes))
    }

    fn put(&mut self, bytes: &[u8]) -> Result<ContentId, NetworkError> {
        check_blob_size(bytes)?;
        let id = ContentId::of(bytes);
        // A blob that is there is read and verified, so that a damaged one is
        // written again. One that cannot be read is written again as well.
        if !matches!(self.get(&id), Ok(Some(_))) {
            write_atomic_bytes(&self.path(&id), bytes)?;
        }
        self.corrupted.borrow_mut().remove(&id);
        Ok(id)
    }

    fn delete(&mut self, id: &ContentId) -> Result<(), NetworkError> {
        let path = self.path(id);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(NetworkError::new(
                    NetworkCode::StateUnwritable,
                    format!("cannot delete {}: {error}", path.display()),
                ));
            }
        }
        self.corrupted.borrow_mut().remove(id);
        Ok(())
    }

    fn size_of(&self, id: &ContentId) -> Option<u64> {
        self.file_size(id)
    }

    fn ids(&self) -> Result<Vec<ContentId>, NetworkError> {
        let mut ids: Vec<ContentId> = Vec::new();
        for group in names_in(&self.root)? {
            for name in names_in(&self.root.join(&group))? {
                let Ok(id) = name.parse::<ContentId>() else {
                    continue;
                };
                if group_of(&name) == group && self.file_size(&id).is_some() {
                    ids.push(id);
                }
            }
        }
        ids.sort_unstable();
        Ok(ids)
    }

    fn corrupted(&self) -> Vec<ContentId> {
        self.corrupted.borrow().iter().copied().collect()
    }
}

/// Why a site is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum PinReason {
    /// It is published by this computer.
    Published {
        /// The site.
        site: SiteId,
    },
    /// It is kept for another node, which published it.
    Hosted {
        /// The site.
        site: SiteId,
        /// The node it is kept for.
        for_peer: NodeId,
    },
    /// The person fetched or imported it. Only the person ends this, also when
    /// the publisher withdraws the site.
    Fetched {
        /// The site.
        site: SiteId,
    },
}

impl PinReason {
    /// The site.
    pub fn site(&self) -> SiteId {
        match self {
            PinReason::Published { site }
            | PinReason::Hosted { site, .. }
            | PinReason::Fetched { site } => *site,
        }
    }
}

/// One thing that is kept, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    /// The root of the version. Everything reachable from it is kept.
    pub root: ContentId,
    /// Why.
    pub reason: PinReason,
    /// Since when, in Unix seconds.
    pub since: u64,
    /// Whether the root is that of a sealed site. Written only if it is.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sealed: bool,
}

/// The form `skip_serializing_if` asks for.
fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PinsFile {
    schema_version: u32,
    kind: String,
    pins: Vec<Pin>,
}

/// What a walk from some roots found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Walk {
    /// Every blob that is reachable, whether it is there or not.
    pub ids: BTreeSet<ContentId>,
    /// The manifests that are not there or not valid. What is behind them is
    /// not known, so it is not among the reachable ones.
    pub unreadable: BTreeSet<ContentId>,
}

impl Walk {
    /// Everything reachable from one tree manifest, that is from the root of an
    /// open site.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`].
    pub fn of(store: &dyn BlobStore, root: &ContentId) -> Result<Walk, NetworkError> {
        let mut walk = Walk::default();
        walk.add(store, root)?;
        Ok(walk)
    }

    /// Everything reachable from the root of a version, open or sealed.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`].
    pub fn of_version(store: &dyn BlobStore, record: &SiteRecord) -> Result<Walk, NetworkError> {
        let mut walk = Walk::default();
        if record.sealed.is_some() {
            walk.add_sealed(store, &record.root)?;
        } else {
            walk.add(store, &record.root)?;
        }
        Ok(walk)
    }

    fn add_sealed(&mut self, store: &dyn BlobStore, root: &ContentId) -> Result<(), NetworkError> {
        self.ids.insert(*root);
        let parsed = store.get(root)?.map(|bytes| SealedRoot::from_bytes(&bytes));
        let Some(Ok(parsed)) = parsed else {
            self.unreadable.insert(*root);
            return Ok(());
        };
        self.ids.insert(parsed.head);
        for id in &parsed.lists {
            self.ids.insert(*id);
            let list = store.get(id)?.map(|bytes| SealedList::from_bytes(&bytes));
            match list {
                Some(Ok(list)) => self.ids.extend(list.blobs.iter().map(|(blob, _)| *blob)),
                _ => {
                    self.unreadable.insert(*id);
                }
            }
        }
        Ok(())
    }

    fn add(&mut self, store: &dyn BlobStore, root: &ContentId) -> Result<(), NetworkError> {
        self.ids.insert(*root);
        let tree = store
            .get(root)?
            .map(|bytes| TreeManifest::from_bytes(&bytes));
        let Some(Ok(tree)) = tree else {
            self.unreadable.insert(*root);
            return Ok(());
        };
        let files: BTreeSet<ContentId> = tree.entries.iter().map(|entry| entry.file).collect();
        for file in files {
            self.ids.insert(file);
            let manifest = store
                .get(&file)?
                .map(|bytes| FileManifest::from_bytes(&bytes));
            match manifest {
                Some(Ok(manifest)) => self.ids.extend(manifest.chunks),
                _ => {
                    self.unreadable.insert(file);
                }
            }
        }
        Ok(())
    }

    /// The first blob that is not in the store, if any. The chunks are not
    /// read.
    pub fn first_missing(&self, store: &dyn BlobStore) -> Option<ContentId> {
        self.unreadable
            .iter()
            .chain(self.ids.iter().filter(|id| !store.has(id)))
            .next()
            .copied()
    }

    /// The size of all of it that is in the store, each blob counted once.
    pub fn size(&self, store: &dyn BlobStore) -> u64 {
        self.ids
            .iter()
            .filter_map(|id| store.size_of(id))
            .fold(0u64, u64::saturating_add)
    }
}

/// What is kept, and why. The same content may be kept for several reasons.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pins {
    pins: Vec<Pin>,
}

impl Pins {
    /// Keeps a site for a reason. An older version that was kept for the same
    /// reason is not kept any more. Returns whether there was one.
    pub fn replace(&mut self, pin: Pin) -> bool {
        let before = self.pins.len();
        self.pins.retain(|other| other.reason != pin.reason);
        let replaced = self.pins.len() < before;
        self.pins.push(pin);
        replaced
    }

    /// Drops every pin for which `unwanted` says so. Returns whether there
    /// was one.
    pub fn drop_where(&mut self, unwanted: impl Fn(&Pin) -> bool) -> bool {
        let before = self.pins.len();
        self.pins.retain(|pin| !unwanted(pin));
        self.pins.len() < before
    }

    /// Every pin.
    pub fn iter(&self) -> impl Iterator<Item = &Pin> {
        self.pins.iter()
    }

    /// The pin with this reason.
    pub fn get(&self, reason: &PinReason) -> Option<&Pin> {
        self.pins.iter().find(|pin| pin.reason == *reason)
    }

    /// Whether exactly this version of a site is kept, for whatever reason.
    pub fn holds(&self, site: &SiteId, root: &ContentId) -> bool {
        self.pins
            .iter()
            .any(|pin| pin.reason.site() == *site && pin.root == *root)
    }

    /// Everything reachable from every pin.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`].
    pub fn walk(&self, store: &dyn BlobStore) -> Result<Walk, NetworkError> {
        self.walk_where(store, |_| true)
    }

    /// Everything reachable from what is hosted for one node.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`].
    pub fn walk_hosted(&self, store: &dyn BlobStore, peer: &NodeId) -> Result<Walk, NetworkError> {
        self.walk_where(
            store,
            |pin| matches!(pin.reason, PinReason::Hosted { for_peer, .. } if for_peer == *peer),
        )
    }

    /// Everything reachable from the pins for which `wanted` says so.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`].
    pub fn walk_where(
        &self,
        store: &dyn BlobStore,
        wanted: impl Fn(&Pin) -> bool,
    ) -> Result<Walk, NetworkError> {
        let mut walk = Walk::default();
        let roots: BTreeSet<(ContentId, bool)> = self
            .pins
            .iter()
            .filter(|pin| wanted(pin))
            .map(|pin| (pin.root, pin.sealed))
            .collect();
        for (root, sealed) in roots {
            if sealed {
                walk.add_sealed(store, &root)?;
            } else {
                walk.add(store, &root)?;
            }
        }
        Ok(walk)
    }

    /// The identifiers of everything reachable from every pin.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`].
    pub fn reachable(&self, store: &dyn BlobStore) -> Result<BTreeSet<ContentId>, NetworkError> {
        Ok(self.walk(store)?.ids)
    }

    /// The JSON document of the pins.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no pins cause.
    pub fn to_json(&self) -> Result<String, NetworkError> {
        to_document(&PinsFile {
            schema_version: SCHEMA_VERSION,
            kind: PINS_KIND.to_owned(),
            pins: self.pins.clone(),
        })
    }

    /// Reads the document of [`Pins::to_json`].
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`].
    pub fn from_json(text: &str) -> Result<Pins, NetworkError> {
        let file: PinsFile = from_document(text)?;
        check_header(file.schema_version, &file.kind, PINS_KIND)?;
        let mut pins = Pins::default();
        for pin in file.pins {
            if pins.replace(pin) {
                return Err(NetworkError::new(
                    NetworkCode::StateInvalid,
                    "a site is pinned twice for one reason",
                ));
            }
        }
        Ok(pins)
    }
}

/// Deletes every blob that no pin reaches, and returns how many bytes that
/// freed. The copies of other computers are not affected.
///
/// # Errors
///
/// * [`NetworkCode::BlobMissing`] if a manifest that is pinned is missing or
///   damaged. What was behind it cannot be told from garbage then, so nothing
///   is deleted.
/// * [`NetworkCode::StateUnreadable`], [`NetworkCode::StateUnwritable`].
pub fn collect_garbage(store: &mut dyn BlobStore, pins: &Pins) -> Result<u64, NetworkError> {
    collect_garbage_except(store, pins, &BTreeSet::new())
}

/// As [`collect_garbage`], and keeps these blobs as well, such as those of a
/// download that is not finished.
///
/// # Errors
///
/// Those of [`collect_garbage`].
pub fn collect_garbage_except(
    store: &mut dyn BlobStore,
    pins: &Pins,
    keep: &BTreeSet<ContentId>,
) -> Result<u64, NetworkError> {
    let walk = pins.walk(store)?;
    if let Some(manifest) = walk.unreadable.first() {
        return Err(NetworkError::new(
            NetworkCode::BlobMissing,
            format!("the pinned manifest {manifest} is not readable; nothing was deleted"),
        ));
    }
    let mut freed: u64 = 0;
    for id in store.ids()? {
        if !walk.ids.contains(&id) && !keep.contains(&id) {
            let size = store.size_of(&id).unwrap_or(0);
            store.delete(&id)?;
            freed = freed.saturating_add(size);
        }
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::content::CHUNK_SIZE;
    use crate::site::TreeBuilder;
    use crate::testing::{Scratch, secret, site_secret};

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).expect("it exists").permissions().mode() & 0o777
    }

    fn check_store(store: &mut dyn BlobStore) {
        let absent = ContentId::of(b"absent");
        assert!(!store.has(&absent));
        assert_eq!(store.get(&absent), Ok(None));
        assert_eq!(store.size_of(&absent), None);
        assert_eq!(store.ids(), Ok(Vec::new()));
        assert_eq!(store.delete(&absent), Ok(()));

        let one = store.put(b"one").expect("stored");
        let three = store.put(b"three").expect("stored");
        assert_eq!(store.put(b"one"), Ok(one));
        assert_eq!(one, ContentId::of(b"one"));
        assert!(store.has(&one));
        assert_eq!(store.get(&one), Ok(Some(b"one".to_vec())));
        assert_eq!(store.size_of(&three), Some(5));
        assert_eq!(store.total_bytes(), Ok(8));
        let mut both = vec![one, three];
        both.sort_unstable();
        assert_eq!(store.ids(), Ok(both));

        store.delete(&three).expect("deleted");
        assert!(!store.has(&three));
        assert_eq!(store.ids(), Ok(vec![one]));
        assert!(store.corrupted().is_empty());
        let error = store.put(&vec![0u8; MAX_BLOB + 1]).expect_err("too large");
        assert_eq!(error.code, NetworkCode::BlobTooLarge);
    }

    #[test]
    fn both_stores_behave_the_same() {
        check_store(&mut MemoryStore::new());
        let scratch = Scratch::new("blobs-same");
        check_store(&mut DirStore::new(scratch.path()));
    }

    fn check_damage(store: &dyn BlobStore, id: &ContentId) {
        assert!(store.has(id));
        assert_eq!(store.get(id), Ok(None));
        assert!(!store.has(id));
        assert_eq!(store.corrupted(), vec![*id]);
    }

    #[test]
    fn a_damaged_blob_counts_as_absent_until_it_is_stored_again() {
        let mut memory = MemoryStore::new();
        let id = memory.put(b"content").expect("stored");
        memory.damage(&id);
        check_damage(&memory, &id);
        memory.put(b"content").expect("repaired");
        assert!(memory.has(&id) && memory.corrupted().is_empty());

        let scratch = Scratch::new("blobs-damage");
        let mut disk = DirStore::new(scratch.path());
        disk.put(b"content").expect("stored");
        fs::write(disk.path(&id), b"Content").expect("damaged");
        check_damage(&disk, &id);
        disk.put(b"content").expect("repaired");
        assert!(disk.has(&id) && disk.corrupted().is_empty());
        assert_eq!(disk.get(&id), Ok(Some(b"content".to_vec())));
    }

    #[test]
    fn the_directory_is_private_and_takes_nothing_else() {
        let scratch = Scratch::new("blobs-directory");
        let mut store = DirStore::new(scratch.path());
        let id = store.put(b"content").expect("stored");
        let path = store.path(&id);
        let name = id.to_string();
        let group = scratch.path().join("blobs").join(&name[3..5]);
        assert_eq!(path, group.join(&name));
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(&group), 0o700);

        // Other names, a blob in the wrong place, and a link are not blobs.
        fs::write(group.join("notes.txt"), b"x").expect("written");
        fs::write(group.join(format!(".{name}.1.tmp")), b"x").expect("written");
        fs::write(scratch.path().join("blobs").join(&name), b"x").expect("written");
        let other = ContentId::of(b"other");
        let wrong = scratch.path().join("blobs").join("wrong");
        fs::create_dir(&wrong).expect("created");
        fs::write(wrong.join(other.to_string()), b"other").expect("written");
        let linked = ContentId::of(b"linked");
        let link = store.path(&linked);
        fs::create_dir_all(link.parent().expect("a parent")).expect("created");
        std::os::unix::fs::symlink(&path, &link).expect("linked");
        assert_eq!(store.ids(), Ok(vec![id]));
        assert!(!store.has(&linked) && !store.has(&other));
        assert_eq!(store.get(&linked), Ok(None));
    }

    fn pin(root: ContentId, number: u8) -> Pin {
        Pin {
            root,
            reason: PinReason::Fetched {
                site: site_secret(number).site_id(),
            },
            since: 5,
            sealed: false,
        }
    }

    fn tree(store: &mut dyn BlobStore, files: &[(&str, Vec<u8>)]) -> ContentId {
        let mut builder = TreeBuilder::default();
        for (path, bytes) in files {
            builder.add_bytes(store, path, bytes).expect("added");
        }
        builder.finish(store).expect("a tree")
    }

    #[test]
    fn what_a_pin_reaches_is_kept_and_nothing_else() {
        let mut store = MemoryStore::new();
        let shared = vec![7u8; CHUNK_SIZE + 1];
        let one = tree(
            &mut store,
            &[("a", shared.clone()), ("b", b"only in one".to_vec())],
        );
        let two = tree(&mut store, &[("a", shared), ("empty", Vec::new())]);
        store.put(b"garbage").expect("stored");

        let mut pins = Pins::default();
        assert!(!pins.replace(pin(one, 1)));
        assert!(!pins.replace(pin(two, 2)));
        let reached = pins.reachable(&store).expect("walked");
        // Two trees, three file manifests, two shared chunks, one chunk.
        assert_eq!(reached.len(), 8);
        assert_eq!(collect_garbage(&mut store, &pins), Ok(7));
        assert_eq!(collect_garbage(&mut store, &pins), Ok(0));
        assert_eq!(store.ids(), Ok(reached.iter().copied().collect()));

        // The other site still needs what the two have in common.
        assert!(pins.drop_where(|pin| pin.root == one));
        assert!(!pins.drop_where(|pin| pin.root == one));
        assert!(collect_garbage(&mut store, &pins).expect("collected") > 0);
        let walk = Walk::of(&store, &two).expect("walked");
        assert_eq!(walk.first_missing(&store), None);
        assert_eq!(store.total_bytes(), Ok(walk.size(&store)));
        assert!(!store.has(&ContentId::of(b"only in one")));

        let keep = BTreeSet::from([two]);
        let freed = collect_garbage_except(&mut store, &Pins::default(), &keep);
        assert!(freed.expect("collected") > 0);
        assert_eq!(store.ids(), Ok(vec![two]));
    }

    #[test]
    fn nothing_is_deleted_behind_a_damaged_manifest() {
        let mut store = MemoryStore::new();
        let root = tree(&mut store, &[("a", b"text".to_vec())]);
        let mut pins = Pins::default();
        pins.replace(pin(root, 1));
        store.damage(&root);
        let error = collect_garbage(&mut store, &pins).expect_err("refused");
        assert_eq!(error.code, NetworkCode::BlobMissing);
        assert!(store.has(&ContentId::of(b"text")));
        let walk = Walk::of(&store, &root).expect("walked");
        assert_eq!(walk.first_missing(&store), Some(root));
    }

    #[test]
    fn pins_read_back() {
        let site = site_secret(1).site_id();
        let for_peer = secret(2).node_id();
        let root = ContentId::of(b"root");
        let mut pins = Pins::default();
        for reason in [
            PinReason::Published { site },
            PinReason::Hosted { site, for_peer },
            PinReason::Fetched { site },
        ] {
            assert!(!pins.replace(Pin {
                root,
                reason,
                since: 5,
                sealed: false,
            }));
        }
        let text = pins.to_json().expect("written");
        // Only the pin of a sealed site says whether it is one.
        assert!(!text.contains("sealed"));
        assert_eq!(Pins::from_json(&text), Ok(pins.clone()));
        assert!(pins.holds(&site, &root));
        // A newer version takes the place of the old one.
        let newer = Pin {
            root: ContentId::of(b"newer"),
            reason: PinReason::Fetched { site },
            since: 6,
            sealed: true,
        };
        assert!(pins.replace(newer));
        let text = pins.to_json().expect("written");
        assert_eq!(Pins::from_json(&text), Ok(pins.clone()));
        assert_eq!(pins.iter().count(), 3);
        assert_eq!(pins.get(&newer.reason), Some(&newer));

        for wrong in [
            text.replace(PINS_KIND, "tur-network-other"),
            text.replace("\"since\"", "\"more\": 1, \"since\""),
            text.replace("\"fetched\"", "\"published\""),
            text.replace("\"fetched\"", "\"stolen\""),
        ] {
            assert_ne!(wrong, text);
            let error = Pins::from_json(&wrong).expect_err("refused");
            assert_eq!(error.code, NetworkCode::StateInvalid);
        }
    }
}
