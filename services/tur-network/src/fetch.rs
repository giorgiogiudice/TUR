// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Fetching one version of a site from whoever has it.
//!
//! A [`Download`] begins with the identifier of a tree manifest and knows
//! nothing else. It wants that blob; from the tree it learns which file
//! manifests it needs, and from those which chunks. A sealed version begins
//! with its root, and the lists behind that name every chunk; no key is needed
//! and nothing is decrypted. The download is complete when nothing is wanted
//! any more. Blobs that are in the store already are not asked for, which makes
//! a new version of a site cheap to fetch.
//!
//! A blob is in one of three states:
//!
//! ```text
//! ready ──assign──▶ asked of one source ──arrived──▶ stored
//!   ▲                          │
//!   └── missing, wrong, broken ┘
//! ```
//!
//! No source is trusted. What arrives is hashed, and wrong bytes are dropped,
//! counted against the source, and asked for from another one. A source that
//! sent [`MAX_WRONG`] wrong blobs is asked for nothing more.
//!
//! The download decides what to ask of whom; [`crate::node`] sends the
//! questions and reports the answers.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::blobstore::BlobStore;
use crate::codes::{NetworkCode, NetworkError};
use crate::content::{ContentId, FileManifest, TreeManifest};
use crate::identity::NodeId;
use crate::seal::HEAD_SIZE;
use crate::sealed::{SealedList, SealedRoot, check_len};
use crate::site::SiteRecord;

/// The most blobs one node is asked for at a time, over all downloads.
pub const MAX_IN_FLIGHT: usize = 4;

/// After this many wrong blobs a source is not used any more.
pub const MAX_WRONG: u32 = 3;

/// What a blob is in the site, and what must be true of it there.
///
/// The same bytes can be several things at once: a published file may happen
/// to be a copy of a manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// The tree manifest.
    Tree,
    /// The manifest of a file that has this size according to the tree.
    File { size: u64 },
    /// A chunk of this length.
    Chunk { len: u64 },
    /// The root of a sealed version.
    SealedRoot,
    /// The head of a sealed version.
    SealedHead,
    /// The list at this position of a sealed version.
    SealedList { position: usize, last: bool },
    /// A chunk of a sealed version, which has this length in its list.
    SealedChunk { len: u64 },
}

impl Part {
    /// How long it is, if that is known before it arrives.
    fn known_len(self) -> Option<u64> {
        match self {
            Part::Chunk { len } | Part::SealedChunk { len } => Some(len),
            Part::SealedHead => Some(HEAD_SIZE as u64),
            Part::Tree | Part::File { .. } | Part::SealedRoot | Part::SealedList { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Source {
    /// How many wrong blobs it sent.
    wrong: u32,
    /// What it does not have or sent wrongly. Not asked of it again until
    /// [`Download::retry`].
    lacks: BTreeSet<ContentId>,
    asked: BTreeSet<ContentId>,
    /// Its stream broke. Nothing is asked until [`Download::retry`] or
    /// [`Download::add_source`].
    paused: bool,
}

impl Source {
    fn usable(&self) -> bool {
        !self.paused && self.wrong < MAX_WRONG
    }
}

/// What became of a blob that arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    /// It was right and is stored.
    Stored,
    /// It was wrong and was dropped.
    Wrong,
    /// It is not waited for any more. It was dropped.
    Unasked,
}

/// The download of one version of a site.
#[derive(Debug, Clone)]
pub struct Download {
    root: ContentId,
    /// The most bytes it may be, without what is in `held`.
    limit: Option<u64>,
    held: BTreeSet<ContentId>,
    /// Every blob that is known to belong to the version.
    parts: BTreeMap<ContentId, BTreeSet<Part>>,
    /// Those of them that are not in the store.
    wanted: BTreeSet<ContentId>,
    /// Those of them that nobody has been asked for.
    ready: VecDeque<ContentId>,
    counted: BTreeSet<ContentId>,
    /// The lists of a sealed version that were read, by their positions.
    lists: BTreeMap<usize, SealedList>,
    /// The store is known to have been damaged, so what is in it is read
    /// before it is relied on.
    careful: bool,
    bytes: u64,
    sources: BTreeMap<NodeId, Source>,
    progress_ms: u64,
}

impl Download {
    /// The download of the version of an open site with this tree manifest.
    ///
    /// `limit` is the most bytes the version may be, each blob counted once
    /// and those in `held` not at all.
    ///
    /// # Errors
    ///
    /// As for [`Download::arrived`], from what is in the store already.
    pub fn new(
        root: ContentId,
        limit: Option<u64>,
        held: BTreeSet<ContentId>,
        store: &dyn BlobStore,
        now_ms: u64,
    ) -> Result<Download, NetworkError> {
        Download::begin((root, Part::Tree), limit, held, store, now_ms)
    }

    /// The download of the version with this record, open or sealed.
    ///
    /// # Errors
    ///
    /// As for [`Download::new`].
    pub fn of_version(
        record: &SiteRecord,
        limit: Option<u64>,
        held: BTreeSet<ContentId>,
        store: &dyn BlobStore,
        now_ms: u64,
    ) -> Result<Download, NetworkError> {
        let part = if record.sealed.is_some() {
            Part::SealedRoot
        } else {
            Part::Tree
        };
        Download::begin((record.root, part), limit, held, store, now_ms)
    }

    fn begin(
        (root, part): (ContentId, Part),
        limit: Option<u64>,
        held: BTreeSet<ContentId>,
        store: &dyn BlobStore,
        now_ms: u64,
    ) -> Result<Download, NetworkError> {
        let mut download = Download {
            root,
            limit,
            held,
            parts: BTreeMap::new(),
            wanted: BTreeSet::new(),
            ready: VecDeque::new(),
            counted: BTreeSet::new(),
            lists: BTreeMap::new(),
            careful: false,
            bytes: 0,
            sources: BTreeMap::new(),
            progress_ms: now_ms,
        };
        download.need(store, vec![(root, part)])?;
        Ok(download)
    }

    /// The most bytes the version may be, as in [`Download::new`].
    pub fn limit(&self) -> Option<u64> {
        self.limit
    }

    /// Lowers the limit. A higher one than there is changes nothing.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::QuotaExceeded`] if the version is known to be larger. The
    /// download is to be given up then.
    pub fn tighten(&mut self, limit: u64) -> Result<(), NetworkError> {
        self.limit = Some(self.limit.map_or(limit, |before| before.min(limit)));
        self.check_limit()
    }

    /// Counts blobs that are not held for another reason any more. `still` are
    /// those that are.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::QuotaExceeded`] if that brings the version above the
    /// limit. The download is to be given up then.
    pub fn unhold(
        &mut self,
        still: &BTreeSet<ContentId>,
        store: &dyn BlobStore,
    ) -> Result<(), NetworkError> {
        let gone: Vec<ContentId> = self.held.difference(still).copied().collect();
        for id in gone {
            self.held.remove(&id);
            // One that is not known to belong to the version is counted when
            // that turns out, and one that is not here when it arrives.
            if self.parts.contains_key(&id)
                && let Some(len) = store.size_of(&id)
            {
                self.count(id, len)?;
            }
        }
        Ok(())
    }

    /// The root of the version.
    pub fn root(&self) -> ContentId {
        self.root
    }

    /// How many bytes the version is known to have so far, without what was
    /// held before.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Every blob that is known to belong to the version.
    pub fn ids(&self) -> impl Iterator<Item = ContentId> {
        self.parts.keys().copied()
    }

    /// Whether every blob of the version is in the store.
    pub fn is_complete(&self) -> bool {
        self.wanted.is_empty()
    }

    /// Looks again whether every blob is still in the store, and wants those
    /// that are not. Returns whether the download is complete.
    pub fn confirm(&mut self, store: &dyn BlobStore) -> bool {
        let gone: Vec<ContentId> = self
            .parts
            .keys()
            .copied()
            .filter(|id| !self.wanted.contains(id) && !store.has(id))
            .collect();
        for id in gone {
            self.want(id);
        }
        self.is_complete()
    }

    /// Adds a node that says it has the version, or gives one that is known
    /// another chance. Wrong blobs are not forgotten.
    pub fn add_source(&mut self, node: NodeId) {
        let source = self.sources.entry(node).or_default();
        source.paused = false;
        source.lacks.clear();
    }

    /// Takes a node away.
    pub fn remove_source(&mut self, node: &NodeId) {
        if let Some(source) = self.sources.remove(node) {
            self.ready.extend(source.asked);
        }
    }

    /// Whether there is something to ask this node for.
    pub fn has_work_for(&self, node: &NodeId) -> bool {
        self.sources.get(node).is_some_and(|source| {
            source.usable() && self.ready.iter().any(|id| !source.lacks.contains(id))
        })
    }

    /// Whether some node has been asked for something, or can be.
    pub fn is_moving(&self) -> bool {
        self.sources
            .iter()
            .any(|(node, source)| !source.asked.is_empty() || self.has_work_for(node))
    }

    /// Chooses what to ask a node for next, at most `room` blobs.
    pub fn assign(&mut self, node: &NodeId, room: usize) -> Vec<ContentId> {
        let mut chosen: Vec<ContentId> = Vec::new();
        let Some(source) = self.sources.get_mut(node) else {
            return chosen;
        };
        if !source.usable() {
            return chosen;
        }
        let mut passed: Vec<ContentId> = Vec::new();
        while chosen.len() < room {
            let Some(id) = self.ready.pop_front() else {
                break;
            };
            if source.lacks.contains(&id) {
                passed.push(id);
            } else {
                source.asked.insert(id);
                chosen.push(id);
            }
        }
        for id in passed.into_iter().rev() {
            self.ready.push_front(id);
        }
        chosen
    }

    /// A node sent a blob it was asked for.
    ///
    /// # Errors
    ///
    /// The download has failed as a whole and is to be given up:
    ///
    /// * [`NetworkCode::ManifestInvalid`] and the other codes of the
    ///   manifests, or [`NetworkCode::SealFormInvalid`] and
    ///   [`NetworkCode::SealLengthInvalid`] for a sealed site, if the
    ///   publisher made a site that breaks a rule. The hash was right, so it is
    ///   not the fault of the source.
    /// * [`NetworkCode::QuotaExceeded`] above the limit. The blob was not
    ///   stored then.
    /// * The errors of the store.
    pub fn arrived(
        &mut self,
        from: &NodeId,
        id: &ContentId,
        bytes: &[u8],
        store: &mut dyn BlobStore,
        now_ms: u64,
    ) -> Result<Arrival, NetworkError> {
        let Some(source) = self.sources.get_mut(from) else {
            return Ok(Arrival::Unasked);
        };
        if !source.asked.remove(id) {
            return Ok(Arrival::Unasked);
        }
        if ContentId::of(bytes) != *id {
            source.wrong = source.wrong.saturating_add(1);
            source.lacks.insert(*id);
            self.ready.push_front(*id);
            return Ok(Arrival::Wrong);
        }
        self.progress_ms = now_ms;
        self.wanted.remove(id);
        let parts: Vec<Part> = self
            .parts
            .get(id)
            .map(|parts| parts.iter().copied().collect())
            .unwrap_or_default();
        self.count(*id, bytes.len() as u64)?;
        let mut next: Vec<(ContentId, Part)> = Vec::new();
        for part in parts {
            self.read_part(part, bytes, &mut next)?;
        }
        store.put(bytes)?;
        self.need(store, next)?;
        Ok(Arrival::Stored)
    }

    /// A node does not have a blob it was asked for.
    pub fn missing(&mut self, from: &NodeId, id: &ContentId) {
        if let Some(source) = self.sources.get_mut(from)
            && source.asked.remove(id)
        {
            source.lacks.insert(*id);
            self.ready.push_back(*id);
        }
    }

    /// The stream to a node broke, and with it every question that has no
    /// answer yet.
    pub fn broken(&mut self, from: &NodeId) {
        if let Some(source) = self.sources.get_mut(from) {
            source.paused = true;
            self.ready.extend(std::mem::take(&mut source.asked));
        }
    }

    /// Lets every source be asked again for what it did not have.
    pub fn retry(&mut self) {
        for source in self.sources.values_mut() {
            source.paused = false;
            source.lacks.clear();
        }
    }

    /// When the last right blob arrived, or the download began.
    pub fn progress_ms(&self) -> u64 {
        self.progress_ms
    }

    fn want(&mut self, id: ContentId) {
        if self.wanted.insert(id) {
            self.ready.push_back(id);
        }
    }

    fn count(&mut self, id: ContentId, len: u64) -> Result<(), NetworkError> {
        if self.held.contains(&id) || !self.counted.insert(id) {
            return Ok(());
        }
        self.bytes = self.bytes.saturating_add(len);
        self.check_limit()
    }

    fn check_limit(&self) -> Result<(), NetworkError> {
        match self.limit {
            Some(limit) if self.bytes > limit => Err(NetworkError::new(
                NetworkCode::QuotaExceeded,
                format!("{} has more than {limit} bytes", self.root),
            )),
            _ => Ok(()),
        }
    }

    /// Notes blobs that belong to the version, wants those that are not in the
    /// store, and goes on behind those that are.
    fn need(
        &mut self,
        store: &dyn BlobStore,
        mut open: Vec<(ContentId, Part)>,
    ) -> Result<(), NetworkError> {
        while let Some((id, part)) = open.pop() {
            if !self.parts.entry(id).or_default().insert(part) {
                continue;
            }
            // How long a chunk is, is known before it arrives.
            let known_len = part.known_len();
            if let Some(len) = known_len {
                self.count(id, len)?;
            }
            if self.wanted.contains(&id) {
                continue;
            }
            // The size of a chunk is enough, so that a large site that is here
            // already need not be read; but not if other blobs are damaged.
            self.careful = self.careful || !store.corrupted().is_empty();
            if known_len.is_some()
                && !self.careful
                && store.has(&id)
                && store.size_of(&id) == known_len
            {
                continue;
            }
            match store.get(&id)? {
                Some(bytes) => {
                    self.count(id, bytes.len() as u64)?;
                    self.read_part(part, &bytes, &mut open)?;
                }
                None => self.want(id),
            }
        }
        Ok(())
    }

    /// Checks a blob for its place in the site and lists what is needed next.
    fn read_part(
        &mut self,
        part: Part,
        bytes: &[u8],
        next: &mut Vec<(ContentId, Part)>,
    ) -> Result<(), NetworkError> {
        let lying = |detail: String| NetworkError::new(NetworkCode::ManifestInvalid, detail);
        match part {
            Part::Tree => {
                let tree = TreeManifest::from_bytes(bytes)?;
                for entry in tree.entries {
                    next.push((entry.file, Part::File { size: entry.size }));
                }
            }
            Part::File { size } => {
                let manifest = FileManifest::from_bytes(bytes)?;
                if manifest.size != size {
                    return Err(lying(format!(
                        "a file has {} bytes, and {size} in the list of files",
                        manifest.size
                    )));
                }
                for (position, chunk) in manifest.chunks.iter().enumerate() {
                    let len = manifest.chunk_length(position) as u64;
                    next.push((*chunk, Part::Chunk { len }));
                }
            }
            Part::Chunk { len } => {
                if bytes.len() as u64 != len {
                    return Err(lying(format!(
                        "a chunk has {} bytes, and {len} in the list of chunks",
                        bytes.len()
                    )));
                }
            }
            Part::SealedRoot => {
                let root = SealedRoot::from_bytes(bytes)?;
                next.push((root.head, Part::SealedHead));
                let count = root.lists.len();
                for (position, list) in root.lists.into_iter().enumerate() {
                    let last = position + 1 == count;
                    next.push((list, Part::SealedList { position, last }));
                }
            }
            Part::SealedHead => check_len(bytes.len() as u64, HEAD_SIZE as u64)?,
            Part::SealedList { position, last } => {
                let list = SealedList::from_bytes(bytes)?;
                list.check_place(last)?;
                // They arrive in any order, so each is compared with both sides.
                let before = position.checked_sub(1);
                if let Some(before) = before.and_then(|before| self.lists.get(&before)) {
                    list.check_after(before)?;
                }
                if let Some(after) = self.lists.get(&(position + 1)) {
                    after.check_after(&list)?;
                }
                for (chunk, len) in &list.blobs {
                    next.push((*chunk, Part::SealedChunk { len: *len }));
                }
                self.lists.insert(position, list);
            }
            Part::SealedChunk { len } => check_len(bytes.len() as u64, len)?,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blobstore::{MemoryStore, Walk};
    use crate::content::{CHUNK_SIZE, TreeEntry};
    use crate::sealed::{Listing, MAX_LIST_ENTRIES};
    use crate::site::{SEALED_VERSION, SealedPart, TreeBuilder};
    use crate::testing::{publish_sealed, secret, site_secret};

    fn node(number: u8) -> NodeId {
        secret(number).node_id()
    }

    /// A store with a site of two files, five blobs of chunks in all, and one
    /// that is empty.
    fn publisher() -> (MemoryStore, ContentId) {
        let mut store = MemoryStore::new();
        let mut builder = TreeBuilder::default();
        let large: Vec<u8> = (0..3 * CHUNK_SIZE + 9)
            .map(|index| (index / 1000) as u8)
            .collect();
        for (path, bytes) in [("a", large), ("b", b"text".to_vec()), ("c", Vec::new())] {
            builder.add_bytes(&mut store, path, &bytes).expect("added");
        }
        let root = builder.finish(&mut store).expect("a tree");
        (store, root)
    }

    fn start(root: ContentId, limit: Option<u64>, store: &MemoryStore) -> Download {
        Download::new(root, limit, BTreeSet::new(), store, 0).expect("begun")
    }

    fn bytes_of(store: &MemoryStore, id: &ContentId) -> Vec<u8> {
        store.get(id).expect("read").expect("there")
    }

    /// Lets one node answer rightly until there is nothing left to ask it.
    fn serve(
        download: &mut Download,
        from: &NodeId,
        source: &MemoryStore,
        target: &mut MemoryStore,
    ) -> Result<usize, NetworkError> {
        let mut answered = 0;
        loop {
            let ids = download.assign(from, MAX_IN_FLIGHT);
            assert!(ids.len() <= MAX_IN_FLIGHT);
            if ids.is_empty() {
                return Ok(answered);
            }
            for id in ids {
                let bytes = bytes_of(source, &id);
                let arrival = download.arrived(from, &id, &bytes, target, 5)?;
                assert_eq!(arrival, Arrival::Stored);
                answered += 1;
            }
        }
    }

    #[test]
    fn a_site_is_fetched_from_its_root_alone() {
        let (source, root) = publisher();
        let mut target = MemoryStore::new();
        let mut download = start(root, None, &target);
        assert!(!download.is_complete());
        assert!(!download.has_work_for(&node(1)));
        assert_eq!(download.assign(&node(1), 4), Vec::new());
        download.add_source(node(1));
        assert!(download.has_work_for(&node(1)));
        let count = source.ids().expect("listed").len();
        let answered = serve(&mut download, &node(1), &source, &mut target);
        assert_eq!(answered, Ok(count));
        assert!(download.confirm(&target));
        assert_eq!(download.progress_ms(), 5);
        assert_eq!(target.ids(), source.ids());
        assert_eq!(Ok(download.bytes()), source.total_bytes());
        assert_eq!(download.ids().count(), count);

        // Once more, and everything is there already.
        let again = start(root, None, &target);
        assert!(again.is_complete());
        assert_eq!(again.bytes(), download.bytes());
    }

    #[test]
    fn wrong_bytes_are_dropped_and_asked_for_elsewhere() {
        let (source, root) = publisher();
        let mut target = MemoryStore::new();
        let mut download = start(root, None, &target);
        let (bad, good) = (node(1), node(2));
        download.add_source(bad);
        assert_eq!(download.assign(&bad, 4), vec![root]);
        let result = download.arrived(&bad, &root, b"evil", &mut target, 5);
        assert_eq!(result, Ok(Arrival::Wrong));
        assert_eq!(target.ids(), Ok(Vec::new()));
        assert_eq!(download.progress_ms(), 0);
        // Not asked of the same node again.
        assert!(!download.has_work_for(&bad));
        assert!(!download.is_moving());
        download.add_source(good);
        assert!(download.is_moving());
        assert_eq!(download.assign(&good, 1), vec![root]);
        let tree = bytes_of(&source, &root);
        let result = download.arrived(&good, &root, &tree, &mut target, 5);
        assert_eq!(result, Ok(Arrival::Stored));
        for _ in 1..MAX_WRONG {
            let id = download.assign(&bad, 1)[0];
            let result = download.arrived(&bad, &id, b"evil", &mut target, 5);
            assert_eq!(result, Ok(Arrival::Wrong));
        }
        // Given up for good, also after a new start.
        download.add_source(bad);
        download.retry();
        assert!(!download.has_work_for(&bad));
        assert_eq!(download.assign(&bad, 4), Vec::new());
        serve(&mut download, &good, &source, &mut target).expect("served");
        assert!(download.confirm(&target));
    }

    #[test]
    fn what_nobody_asked_for_is_not_stored() {
        let (source, root) = publisher();
        let mut target = MemoryStore::new();
        let mut download = start(root, None, &target);
        download.add_source(node(1));
        let tree = bytes_of(&source, &root);
        for from in [node(1), node(2)] {
            let result = download.arrived(&from, &root, &tree, &mut target, 5);
            assert_eq!(result, Ok(Arrival::Unasked));
        }
        assert_eq!(target.ids(), Ok(Vec::new()));
    }

    #[test]
    fn a_source_that_lacks_something_or_breaks_is_replaced() {
        let (source, root) = publisher();
        let mut target = MemoryStore::new();
        let mut download = start(root, None, &target);
        download.add_source(node(1));
        assert_eq!(download.assign(&node(1), 4), vec![root]);
        assert!(download.is_moving());
        download.missing(&node(1), &root);
        assert!(!download.is_moving());
        download.retry();
        assert_eq!(download.assign(&node(1), 4), vec![root]);
        download.broken(&node(1));
        assert!(!download.has_work_for(&node(1)));
        download.add_source(node(1));
        assert_eq!(download.assign(&node(1), 4), vec![root]);
        // What was asked of a node that is taken away is asked of another.
        download.remove_source(&node(1));
        download.add_source(node(2));
        serve(&mut download, &node(2), &source, &mut target).expect("served");
        assert!(download.confirm(&target));

        // A blob that is lost in the meantime is wanted again.
        target.delete(&root).expect("deleted");
        assert!(!download.confirm(&target));
        assert_eq!(download.assign(&node(2), 4), vec![root]);
    }

    #[test]
    fn a_damaged_store_is_read_before_it_is_relied_on() {
        let (source, root) = publisher();
        let mut target = source.clone();
        let ids = target.ids().expect("listed");
        for id in &ids {
            target.damage(id);
        }
        // The damage is noticed at the first blob that is read, and then every
        // chunk is read as well, although its size is right.
        let mut download = start(root, None, &target);
        download.add_source(node(1));
        let answered = serve(&mut download, &node(1), &source, &mut target);
        assert_eq!(answered, Ok(ids.len()));
        assert!(download.confirm(&target));
        for id in &ids {
            assert_eq!(bytes_of(&target, id), bytes_of(&source, id));
        }
    }

    #[test]
    fn a_limit_stops_the_download() {
        let (source, root) = publisher();
        let total = source.total_bytes().expect("counted");
        for (limit, enough) in [(total, true), (total - 1, false), (10, false)] {
            let mut target = MemoryStore::new();
            let mut download = start(root, Some(limit), &target);
            download.add_source(node(1));
            match serve(&mut download, &node(1), &source, &mut target) {
                Ok(_) => assert!(enough && download.confirm(&target)),
                Err(error) => {
                    assert!(!enough);
                    assert_eq!(error.code, NetworkCode::QuotaExceeded);
                }
            }
            assert!(target.total_bytes().expect("counted") <= limit);
        }
        // What is held already is not counted.
        let held: BTreeSet<ContentId> = Walk::of(&source, &root).expect("walked").ids;
        let download = Download::new(root, Some(0), held.clone(), &source, 0);
        assert!(download.expect("begun").is_complete());

        // It is as soon as it is not held any more.
        let mut download =
            Download::new(root, Some(total), held.clone(), &source, 0).expect("begun");
        assert_eq!(download.unhold(&held, &source), Ok(()));
        assert_eq!(download.bytes(), 0);
        assert_eq!(download.unhold(&BTreeSet::new(), &source), Ok(()));
        assert_eq!(download.bytes(), total);
        assert_eq!(download.tighten(total + 1), Ok(()));
        assert_eq!(download.limit(), Some(total));
        let error = download.tighten(total - 1).expect_err("too large");
        assert_eq!(error.code, NetworkCode::QuotaExceeded);
        let mut download = Download::new(root, Some(0), held, &source, 0).expect("begun");
        let error = download
            .unhold(&BTreeSet::new(), &source)
            .expect_err("too large");
        assert_eq!(error.code, NetworkCode::QuotaExceeded);
    }

    #[test]
    fn a_site_that_does_not_add_up_is_given_up() {
        let mut source = MemoryStore::new();
        let chunk = source.put(b"four").expect("stored");
        let manifest = FileManifest::new(5, vec![chunk]).expect("a manifest");
        let bytes = manifest.to_bytes().expect("written");
        let file = source.put(&bytes).expect("stored");
        // First the tree tells another size than the file, then the file
        // another one than the chunk.
        for size in [6, 5] {
            let tree = TreeManifest::new(vec![TreeEntry {
                path: "a".to_owned(),
                file,
                size,
                media_type: "text/plain".to_owned(),
            }]);
            let bytes = tree.expect("a tree").to_bytes().expect("written");
            let root = source.put(&bytes).expect("stored");
            let mut target = MemoryStore::new();
            let mut download = start(root, None, &target);
            download.add_source(node(1));
            let error = serve(&mut download, &node(1), &source, &mut target);
            let error = error.expect_err("given up");
            assert_eq!(error.code, NetworkCode::ManifestInvalid);
            // The same from the store.
            let result = Download::new(root, None, BTreeSet::new(), &source, 0);
            let error = result.expect_err("given up");
            assert_eq!(error.code, NetworkCode::ManifestInvalid);
        }
    }

    /// A store with a sealed site, and its record.
    fn sealed_publisher() -> (MemoryStore, SiteRecord) {
        let mut store = MemoryStore::new();
        let large: Vec<u8> = (0..2 * CHUNK_SIZE + 9)
            .map(|index| (index / 1000) as u8)
            .collect();
        let files: [(&str, &[u8]); 3] = [("a", &large), ("b", b"text"), ("c", b"")];
        let (_, record, _) = publish_sealed(&mut store, 1, &files, "a title");
        (store, record)
    }

    fn start_sealed(record: &SiteRecord, limit: Option<u64>, store: &MemoryStore) -> Download {
        Download::of_version(record, limit, BTreeSet::new(), store, 0).expect("begun")
    }

    #[test]
    fn a_sealed_site_is_fetched_without_a_key() {
        let (source, record) = sealed_publisher();
        let mut target = MemoryStore::new();
        let mut download = start_sealed(&record, None, &target);
        download.add_source(node(1));
        let answered = serve(&mut download, &node(1), &source, &mut target);
        assert_eq!(answered, Ok(source.ids().expect("listed").len()));
        assert!(download.confirm(&target));
        assert_eq!(target.ids(), source.ids());
        assert_eq!(Ok(download.bytes()), source.total_bytes());
        let listing = Listing::read(&target, &record.root).expect("listed");
        assert_eq!(listing.check_lengths(&target), Ok(()));
        assert!(start_sealed(&record, None, &target).is_complete());

        // What is lost is fetched again: the root, a list, the head, a chunk.
        let chunk = *listing.blobs.keys().next().expect("a chunk");
        for id in [record.root, listing.lists[0], listing.head, chunk] {
            target.delete(&id).expect("deleted");
            assert!(!download.confirm(&target));
            let answered = serve(&mut download, &node(1), &source, &mut target);
            assert_eq!(answered, Ok(1));
            assert!(download.confirm(&target));
        }

        // The record says what the root is, and nothing is guessed.
        let mut open = record.clone();
        open.sealed = None;
        let result = Download::of_version(&open, None, BTreeSet::new(), &source, 0);
        let error = result.expect_err("refused");
        assert_eq!(error.code, NetworkCode::ManifestInvalid);
    }

    #[test]
    fn a_host_gives_up_on_a_sealed_site_larger_than_was_offered() {
        let (source, record) = sealed_publisher();
        let total = source.total_bytes().expect("counted");
        for (limit, enough) in [(total, true), (total - 1, false), (17_000, false)] {
            let mut target = MemoryStore::new();
            let mut download = start_sealed(&record, Some(limit), &target);
            download.add_source(node(1));
            match serve(&mut download, &node(1), &source, &mut target) {
                Ok(_) => assert!(enough && download.confirm(&target)),
                Err(error) => {
                    assert!(!enough);
                    assert_eq!(error.code, NetworkCode::QuotaExceeded);
                    // It is known from the list, before any chunk is asked for.
                    let listing = Listing::read(&source, &record.root).expect("listed");
                    assert!(listing.blobs.keys().all(|id| !target.has(id)));
                }
            }
        }
    }

    /// Stores a root with these lists, whatever is in them.
    fn forge(store: &mut MemoryStore, lists: &[Vec<(ContentId, u64)>]) -> SiteRecord {
        let ids: Vec<ContentId> = lists
            .iter()
            .map(|blobs| {
                let list = serde_json::json!({"v": 1, "kind": "sealed-list", "blobs": blobs});
                store.put(list.to_string().as_bytes()).expect("stored")
            })
            .collect();
        let head = store.put(&vec![7; HEAD_SIZE]).expect("stored");
        let root = SealedRoot { head, lists: ids };
        let root = root.to_bytes().expect("written");
        SiteRecord {
            site: site_secret(1).site_id(),
            seq: 1,
            published_at: 0,
            root: store.put(&root).expect("stored"),
            title: String::new(),
            previous: None,
            sealed: Some(SealedPart {
                v: SEALED_VERSION,
                epoch: 1,
                commit: "0".repeat(64),
            }),
        }
    }

    /// The code with which a host gives up on a site with these lists. It is
    /// the same when all of it is in its store already.
    fn refusal(source: &mut MemoryStore, lists: &[Vec<(ContentId, u64)>]) -> NetworkCode {
        let record = forge(source, lists);
        let mut target = MemoryStore::new();
        let mut download = start_sealed(&record, None, &target);
        download.add_source(node(1));
        let result = serve(&mut download, &node(1), source, &mut target);
        let code = result.expect_err("given up").code;
        let result = Download::of_version(&record, None, BTreeSet::new(), source, 0);
        assert_eq!(result.expect_err("given up").code, code);
        code
    }

    #[test]
    fn sealed_sizes_that_no_padding_gives_are_refused_by_a_host() {
        let mut source = MemoryStore::new();
        for len in [0, 16, 4096, 4113, 262_161] {
            let id = source.put(&vec![1; len]).expect("stored");
            let code = refusal(&mut source, &[vec![(id, len as u64)]]);
            assert_eq!(code, NetworkCode::SealLengthInvalid, "{len}");
        }
        // A length that is possible, and that the chunk does not have.
        let id = source.put(&vec![1; 4112]).expect("stored");
        let code = refusal(&mut source, &[vec![(id, 4368)]]);
        assert_eq!(code, NetworkCode::SealFormInvalid);
    }

    #[test]
    fn lists_that_overlap_or_are_not_full_are_refused_by_a_host() {
        let mut source = MemoryStore::new();
        let id = source.put(&vec![1; 4112]).expect("stored");
        // Every one is the same chunk to the store, so only the lists are wrong.
        let mut all: Vec<(ContentId, u64)> = (0..=MAX_LIST_ENTRIES)
            .map(|number| (ContentId::of(number.to_string().as_bytes()), 4112))
            .collect();
        all.sort_unstable();
        let full = all[..MAX_LIST_ENTRIES].to_vec();
        let rest = all[MAX_LIST_ENTRIES..].to_vec();
        let form = NetworkCode::SealFormInvalid;
        let wrong: [Vec<Vec<(ContentId, u64)>>; 5] = [
            vec![vec![(id, 4112), (id, 4112)]],
            vec![rest.clone(), rest.clone()],
            vec![full.clone(), full.clone()],
            vec![full.clone(), full[5..6].to_vec()],
            vec![vec![]],
        ];
        for (number, lists) in wrong.iter().enumerate() {
            assert_eq!(refusal(&mut source, lists), form, "{number}");
        }
    }
}
