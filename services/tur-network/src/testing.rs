// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Helpers shared by the unit tests.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::identity::NodeSecret;
use crate::site::SiteSecret;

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
