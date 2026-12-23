// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The blobs of this node, used from more than one thread.
//!
//! The files are those of the core's [`DirStore`], in the same place, so the
//! command line of `tur-network` and this daemon see the same store. The core
//! has one store for one node. A daemon that publishes a large directory in the
//! background has a second one that writes to the same files at the same time,
//! and two things could go wrong:
//!
//! * The node deletes what no pin reaches, and nothing pins a site before it
//!   is complete. So whoever stores something in the background has a [`Hold`]
//!   on it, and what is held is not deleted. The hold ends after the node has
//!   pinned the site, or the work has failed.
//! * Two threads that write the same blob would use the same temporary file.
//!   So one blob is written or deleted by one of them at a time. Different
//!   blobs do not wait for each other.
//!
//! A version of a site that a name shows has a hold on it as well, because the
//! core keeps the newest version only ([`Blobs::hold_version`]).
//!
//! What a failed publication has stored stays until the node deletes garbage
//! the next time, as with the command line of the core.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use tur_network::blobstore::{BlobStore, DirStore, Walk};
use tur_network::site::SiteRecord;
use tur_network::{ContentId, NetworkCode, NetworkError};

/// What the users of one store have to tell each other.
#[derive(Debug, Default)]
struct Shared {
    /// The blobs that are being written or deleted.
    busy: Mutex<BTreeSet<ContentId>>,
    done: Condvar,
    /// How many holds there are on each blob.
    held: Mutex<BTreeMap<ContentId, usize>>,
    /// How many bytes the node itself was given to store.
    stored: AtomicU64,
    /// Work in the background is to end.
    stopping: AtomicBool,
}

/// A panic in another thread leaves these sets as usable as they were.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The right to write or delete one blob, until it is dropped.
struct Exclusive<'a> {
    shared: &'a Shared,
    id: ContentId,
}

impl Shared {
    fn exclusive(&self, id: ContentId) -> Exclusive<'_> {
        let mut busy = locked(&self.busy);
        while busy.contains(&id) {
            busy = self.done.wait(busy).unwrap_or_else(PoisonError::into_inner);
        }
        busy.insert(id);
        drop(busy);
        Exclusive { shared: self, id }
    }
}

impl Drop for Exclusive<'_> {
    fn drop(&mut self) {
        locked(&self.shared.busy).remove(&self.id);
        self.shared.done.notify_all();
    }
}

/// Keeps blobs from being deleted until it is dropped.
pub struct Hold {
    shared: Arc<Shared>,
    ids: Mutex<BTreeSet<ContentId>>,
}

impl Hold {
    fn add(&self, id: ContentId) {
        if locked(&self.ids).insert(id) {
            *locked(&self.shared.held).entry(id).or_insert(0) += 1;
        }
    }
}

impl fmt::Debug for Hold {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hold")
            .field("blobs", &locked(&self.ids).len())
            .finish_non_exhaustive()
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let mut held = locked(&self.shared.held);
        for id in locked(&self.ids).iter() {
            let left = held.get(id).copied().unwrap_or(0).saturating_sub(1);
            if left == 0 {
                held.remove(id);
            } else {
                held.insert(*id, left);
            }
        }
    }
}

/// The store of a state directory. Gives out as many handles as are needed.
#[derive(Debug, Clone)]
pub struct Blobs {
    directory: PathBuf,
    shared: Arc<Shared>,
}

impl Blobs {
    /// The store of this state directory. All handles that are used at the
    /// same time have to come from the same value or a clone of it.
    pub fn new(directory: &Path) -> Blobs {
        Blobs {
            directory: directory.to_path_buf(),
            shared: Arc::new(Shared::default()),
        }
    }

    /// The handle for the node.
    pub fn for_node(&self) -> SharedStore {
        self.handle(None)
    }

    /// A handle for work in the background, and the hold on everything that
    /// is stored through it.
    pub fn for_work(&self) -> (SharedStore, Arc<Hold>) {
        let hold = Arc::new(self.new_hold());
        (self.handle(Some(Arc::clone(&hold))), hold)
    }

    fn new_hold(&self) -> Hold {
        Hold {
            shared: Arc::clone(&self.shared),
            ids: Mutex::new(BTreeSet::new()),
        }
    }

    /// A hold on everything that belongs to one version of a site, open or
    /// sealed. `None` if some of it is not here.
    ///
    /// # Errors
    ///
    /// Those of the store.
    pub fn hold_version(&self, record: &SiteRecord) -> Result<Option<Hold>, NetworkError> {
        let store = self.for_node();
        let walk = Walk::of_version(&store, record)?;
        let hold = self.new_hold();
        for id in &walk.ids {
            // A deletion that has begun ends first, and is noticed below.
            let _exclusive = self.shared.exclusive(*id);
            hold.add(*id);
        }
        Ok(walk.first_missing(&store).is_none().then_some(hold))
    }

    fn handle(&self, hold: Option<Arc<Hold>>) -> SharedStore {
        SharedStore {
            files: DirStore::new(&self.directory),
            directory: self.directory.clone(),
            shared: Arc::clone(&self.shared),
            hold,
        }
    }

    /// How many bytes other nodes have sent to be stored here since the daemon
    /// was started, also if some of them were here already.
    pub fn stored_by_node(&self) -> u64 {
        self.shared.stored.load(Ordering::Relaxed)
    }

    /// Makes every handle for work in the background fail from now on, so that
    /// the work ends soon.
    pub fn stop_work(&self) {
        self.shared.stopping.store(true, Ordering::Relaxed);
    }
}

/// One user's handle to the store.
#[derive(Debug)]
pub struct SharedStore {
    files: DirStore,
    directory: PathBuf,
    shared: Arc<Shared>,
    /// Only for work in the background.
    hold: Option<Arc<Hold>>,
}

impl SharedStore {
    /// Work in the background ends when the daemon does.
    fn check_running(&self) -> Result<(), NetworkError> {
        if self.hold.is_some() && self.shared.stopping.load(Ordering::Relaxed) {
            return Err(NetworkError::new(
                NetworkCode::StateUnwritable,
                "the daemon is stopping",
            ));
        }
        Ok(())
    }

    /// Whether a blob that this handle has found damaged is whole again. The
    /// core remembers the damage for each handle, and another handle may have
    /// stored the blob anew.
    fn is_repaired(&self, id: &ContentId) -> bool {
        self.files.size_of(id).is_some()
            && matches!(DirStore::new(&self.directory).get(id), Ok(Some(_)))
    }
}

impl BlobStore for SharedStore {
    fn has(&self, id: &ContentId) -> bool {
        self.files.has(id) || self.is_repaired(id)
    }

    fn get(&self, id: &ContentId) -> Result<Option<Vec<u8>>, NetworkError> {
        self.check_running()?;
        self.files.get(id)
    }

    fn put(&mut self, bytes: &[u8]) -> Result<ContentId, NetworkError> {
        self.check_running()?;
        let id = ContentId::of(bytes);
        let _exclusive = self.shared.exclusive(id);
        match &self.hold {
            Some(hold) => hold.add(id),
            None => {
                let length = bytes.len() as u64;
                self.shared.stored.fetch_add(length, Ordering::Relaxed);
            }
        }
        self.files.put(bytes)
    }

    fn delete(&mut self, id: &ContentId) -> Result<(), NetworkError> {
        let _exclusive = self.shared.exclusive(*id);
        if locked(&self.shared.held).contains_key(id) {
            return Ok(());
        }
        self.files.delete(id)
    }

    fn size_of(&self, id: &ContentId) -> Option<u64> {
        self.files.size_of(id)
    }

    fn ids(&self) -> Result<Vec<ContentId>, NetworkError> {
        self.files.ids()
    }

    fn corrupted(&self) -> Vec<ContentId> {
        let mut ids = self.files.corrupted();
        ids.retain(|id| !self.is_repaired(id));
        ids
    }
}

#[cfg(test)]
mod tests {
    use tur_network::SiteSecret;
    use tur_network::site::{TreeBuilder, sign_version};

    use super::*;
    use crate::testing::Scratch;

    const NOW: u64 = 1_800_000_000;

    /// The record of a version with this root.
    fn record(root: ContentId) -> SiteRecord {
        let secret = SiteSecret::from_seed([1; 32]);
        let signed = sign_version(&secret, None, root, "", NOW);
        signed.expect("signed").1
    }

    #[test]
    fn a_version_is_held_as_a_whole_or_not_at_all() {
        let scratch = Scratch::new("store-version");
        let blobs = Blobs::new(scratch.path());
        let mut node = blobs.for_node();
        let mut builder = TreeBuilder::default();
        for (path, bytes) in [
            ("index.html", b"one".as_slice()),
            ("two.txt", b"two".as_slice()),
        ] {
            builder.add_bytes(&mut node, path, bytes).expect("stored");
        }
        let root = builder.finish(&mut node).expect("stored");
        let version = record(root);
        let ids = node.ids().expect("listed");
        assert!(ids.len() > 3);
        let hold = blobs.hold_version(&version).expect("read").expect("whole");
        for id in &ids {
            node.delete(id).expect("no failure");
        }
        assert_eq!(node.ids().expect("listed").len(), ids.len());
        drop(hold);
        let part = ContentId::of(b"two");
        node.delete(&part).expect("deleted");
        assert!(!node.has(&part));
        assert!(blobs.hold_version(&version).expect("read").is_none());
        // Nothing is left of the attempt.
        node.delete(&root).expect("deleted");
        assert!(!node.has(&root));
        assert!(blobs.hold_version(&version).expect("read").is_none());
    }

    #[test]
    fn what_is_held_is_not_deleted() {
        let scratch = Scratch::new("store-hold");
        let blobs = Blobs::new(scratch.path());
        let mut node = blobs.for_node();
        let (mut work, hold) = blobs.for_work();
        let id = work.put(b"a part of a site").expect("stored");
        node.delete(&id).expect("no failure");
        assert!(node.has(&id));
        // The hold lasts as long as anybody has it.
        drop(work);
        node.delete(&id).expect("no failure");
        assert!(node.has(&id));
        drop(hold);
        node.delete(&id).expect("deleted");
        assert!(!node.has(&id));
    }

    #[test]
    fn two_holds_on_one_blob_are_counted() {
        let scratch = Scratch::new("store-holds");
        let blobs = Blobs::new(scratch.path());
        let mut node = blobs.for_node();
        let (mut one, first) = blobs.for_work();
        let (mut other, second) = blobs.for_work();
        let id = one.put(b"the same").expect("stored");
        assert_eq!(other.put(b"the same"), Ok(id));
        assert_eq!(one.put(b"the same"), Ok(id));
        drop((one, first));
        node.delete(&id).expect("no failure");
        assert!(node.has(&id));
        drop((other, second));
        node.delete(&id).expect("deleted");
        assert!(!node.has(&id));
    }

    #[test]
    fn a_blob_that_another_handle_repaired_counts_again() {
        let scratch = Scratch::new("store-repair");
        let blobs = Blobs::new(scratch.path());
        let mut node = blobs.for_node();
        let id = node.put(b"precious").expect("stored");
        let name = id.to_string();
        let file = scratch.path().join("blobs").join(&name[3..5]).join(&name);
        std::fs::write(&file, b"damaged!").expect("written");
        assert_eq!(node.get(&id), Ok(None));
        assert!(!node.has(&id));
        assert_eq!(node.corrupted(), vec![id]);
        let (mut work, _hold) = blobs.for_work();
        work.put(b"precious").expect("stored");
        assert!(node.has(&id));
        assert_eq!(node.corrupted(), Vec::new());
    }

    #[test]
    fn many_threads_can_store_the_same_blobs() {
        let scratch = Scratch::new("store-threads");
        let blobs = Blobs::new(scratch.path());
        std::thread::scope(|scope| {
            for _ in 0..4 {
                let (mut store, hold) = blobs.for_work();
                scope.spawn(move || {
                    let _hold = hold;
                    for number in 0..20u8 {
                        store.put(&[number; 1000]).expect("stored");
                    }
                });
            }
        });
        let node = blobs.for_node();
        let ids = node.ids().expect("listed");
        assert_eq!(ids.len(), 20);
        assert!(ids.iter().all(|id| matches!(node.get(id), Ok(Some(_)))));
    }

    #[test]
    fn work_ends_when_the_daemon_does_and_the_node_goes_on() {
        let scratch = Scratch::new("store-stop");
        let blobs = Blobs::new(scratch.path());
        let (mut work, _hold) = blobs.for_work();
        blobs.stop_work();
        assert!(work.put(b"one").is_err());
        assert!(blobs.for_node().put(b"one").is_ok());
        assert_eq!(blobs.stored_by_node(), 3);
    }
}
