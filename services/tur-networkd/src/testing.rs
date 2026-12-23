// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! A helper shared by the unit tests.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// A scratch directory that only its owner can enter, removed on drop.
pub(crate) struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// An empty directory of its own for one test.
    pub(crate) fn new(label: &str) -> Scratch {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let process = std::process::id();
        let path = std::env::temp_dir().join(format!("tur-networkd-{process}-{unique}-{label}"));
        let _ = std::fs::remove_dir_all(&path);
        tur_network::files::create_private_directory(&path).expect("the directory is created");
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
