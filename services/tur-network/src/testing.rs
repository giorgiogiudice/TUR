// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Helpers shared by the unit tests.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::blobstore::MemoryStore;
use crate::envelope::Envelope;
use crate::identity::NodeSecret;
use crate::seal::{ReadKey, SealRandom};
use crate::sealed::{SealedBuilder, sign_sealed_version};
use crate::sealkeys::{SealedKeys, SealedSites};
use crate::site::{SiteRecord, SiteSecret};

/// The time at which the tests publish.
const NOW: u64 = 1_800_000_000;

/// A scratch directory removed on drop.
pub(crate) struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// An empty directory of its own for one test.
    pub(crate) fn new(label: &str) -> Scratch {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let process = std::process::id();
        let path = std::env::temp_dir().join(format!("tur-network-{process}-{unique}-{label}"));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("the scratch directory is created");
        Scratch { path }
    }

    /// The directory.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// The secret key whose seed is `number`, 32 times.
pub(crate) fn secret(number: u8) -> NodeSecret {
    NodeSecret::from_seed([number; 32])
}

/// The secret key of a site whose seed is `number`, 32 times.
pub(crate) fn site_secret(number: u8) -> SiteSecret {
    SiteSecret::from_seed([number; 32])
}

/// The same key as that of a sealed site.
pub(crate) fn sealed_secret(number: u8) -> SiteSecret {
    SiteSecret::of_sealed_site([number; 32])
}

/// Seals some files as the first version of the site with this number, in
/// epoch 1, and returns it with its read key.
pub(crate) fn publish_sealed(
    store: &mut MemoryStore,
    number: u8,
    files: &[(&str, &[u8])],
    title: &str,
) -> (Envelope, SiteRecord, ReadKey) {
    let secret = sealed_secret(number);
    let site = secret.site_id();
    let random = SealRandom::from_bytes([number; 48]);
    let key = random.read_key();
    let mut sites = SealedSites::default();
    let mut keys = SealedKeys::default();
    let fresh = (&key, random.generation());
    sites
        .create(site, random.generation(), None)
        .expect("created");
    sites
        .prepare(site, &mut keys, None, fresh, NOW)
        .expect("prepared");
    let mut builder = SealedBuilder::new(&secret, &random.generation());
    for (path, bytes) in files {
        builder.add_bytes(store, path, bytes).expect("added");
    }
    let content = builder.finish(store).expect("finished");
    let signed = sign_sealed_version(store, &secret, &sites, &keys, None, &content, title, NOW);
    let (envelope, record) = signed.expect("signed");
    (envelope, record, key)
}
