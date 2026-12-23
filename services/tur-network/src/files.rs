// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! How state files are read and written.
//!
//! A file is replaced as a whole or not at all: the new content goes to a
//! temporary file in the same directory, is synchronised to the disk and is
//! renamed over the old file. Every file is readable by its owner only, and
//! so is the directory if it is created here.
//!
//! Only one program at a time may change a state directory. Whoever does so
//! holds its [`StateLock`]: the daemon for as long as it runs, a command that
//! writes until it is done. Reading needs no lock, because no file is ever half
//! written.

use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::SCHEMA_VERSION;
use crate::codes::{NetworkCode, NetworkError};

/// The mode of every file in the state directory.
pub const FILE_MODE: u32 = 0o600;

/// The mode of the state directory, when it is created here.
pub const DIRECTORY_MODE: u32 = 0o700;

/// The name of the file in the state directory that [`StateLock`] locks.
pub const LOCK_FILE: &str = "daemon.lock";

/// The right to change a state directory, for as long as the value lives.
///
/// It is a lock of the operating system on [`LOCK_FILE`]. The system releases
/// it when the process ends, however it ends, so a file that is left over
/// locks nobody out. The file itself stays and is empty.
///
/// Dropping the value unlocks the file and does not only close it. A program
/// that this one is just starting has a copy of the open file until it runs,
/// and with that copy the lock would outlive the value for a moment.
#[derive(Debug)]
pub struct StateLock {
    file: File,
}

impl Drop for StateLock {
    fn drop(&mut self) {
        // If this fails, closing the file is what is left.
        let _ = self.file.unlock();
    }
}

impl StateLock {
    /// Takes the lock without waiting. The directory is created if it is
    /// missing.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInUse`] if another program, or this one, has it.
    /// [`NetworkCode::StateUnwritable`] if the file cannot be created or
    /// locked.
    pub fn acquire(directory: &Path) -> Result<StateLock, NetworkError> {
        create_private_directory(directory)?;
        let path = directory.join(LOCK_FILE);
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(FILE_MODE)
            .open(&path)
            .map_err(|error| unwritable(&path, &error))?;
        match file.try_lock() {
            Ok(()) => Ok(StateLock { file }),
            Err(TryLockError::WouldBlock) => Err(NetworkError::new(
                NetworkCode::StateInUse,
                format!("{} is locked", path.display()),
            )),
            Err(TryLockError::Error(error)) => Err(unwritable(&path, &error)),
        }
    }
}

/// Creates a directory and its missing parents, open to the owner only. A
/// directory that exists is left as it is.
///
/// # Errors
///
/// [`NetworkCode::StateUnwritable`] if it cannot be created.
pub fn create_private_directory(directory: &Path) -> Result<(), NetworkError> {
    DirBuilder::new()
        .recursive(true)
        .mode(DIRECTORY_MODE)
        .create(directory)
        .map_err(|error| unwritable(directory, &error))
}

/// The text of a state file, or `None` if there is no such file.
///
/// # Errors
///
/// [`NetworkCode::StateUnreadable`] for any failure but its absence.
pub fn read_optional(path: &Path) -> Result<Option<String>, NetworkError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(NetworkError::new(
            NetworkCode::StateUnreadable,
            format!("cannot read {}: {error}", path.display()),
        )),
    }
}

/// Replaces a state file as a whole. The directory is created if it is
/// missing.
///
/// # Errors
///
/// [`NetworkCode::StateUnwritable`]; the old file is then unchanged.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), NetworkError> {
    write_atomic_bytes(path, text.as_bytes())
}

/// As [`write_atomic`], for bytes that need not be text.
///
/// # Errors
///
/// [`NetworkCode::StateUnwritable`]; the old file is then unchanged.
pub fn write_atomic_bytes(path: &Path, bytes: &[u8]) -> Result<(), NetworkError> {
    let (Some(directory), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(NetworkError::new(
            NetworkCode::StateUnwritable,
            format!("{} does not name a file", path.display()),
        ));
    };
    create_private_directory(directory)?;
    // The process identifier keeps two programs from writing to the same
    // temporary file.
    let temporary: PathBuf = directory.join(format!(
        ".{}.{}.tmp",
        name.to_string_lossy(),
        std::process::id()
    ));
    let result = write_synced(&temporary, bytes)
        .and_then(|()| fs::rename(&temporary, path))
        .and_then(|()| File::open(directory)?.sync_all());
    if let Err(error) = result {
        let _ = fs::remove_file(&temporary);
        return Err(unwritable(path, &error));
    }
    Ok(())
}

/// Writes a new file that only its owner can open, and synchronises it.
fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // Left over from a process that stopped halfway and had the same
    // identifier. Removing it and creating the file exclusively never writes
    // through a symbolic link.
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(FILE_MODE)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn unwritable(path: &Path, error: &io::Error) -> NetworkError {
    NetworkError::new(
        NetworkCode::StateUnwritable,
        format!("cannot write {}: {error}", path.display()),
    )
}

/// The JSON text of a state document.
///
/// # Errors
///
/// [`NetworkCode::StateInvalid`] if it cannot be expressed as JSON, which no
/// document of this crate causes.
pub fn to_document<T: Serialize>(document: &T) -> Result<String, NetworkError> {
    let mut text = serde_json::to_string_pretty(document)
        .map_err(|error| invalid(&format!("cannot be written as JSON{}", place(&error))))?;
    text.push('\n');
    Ok(text)
}

/// Parses a state document strictly.
///
/// # Errors
///
/// [`NetworkCode::StateInvalid`]. The detail says where the text is wrong and
/// does not quote it, because some documents hold secrets.
pub fn from_document<T: DeserializeOwned>(text: &str) -> Result<T, NetworkError> {
    serde_json::from_str(text).map_err(|error| {
        invalid(&format!(
            "not a document of the expected form{}",
            place(&error)
        ))
    })
}

/// Checks the version and the kind every state document begins with.
///
/// # Errors
///
/// [`NetworkCode::StateInvalid`] if either is not the expected one.
pub fn check_header(version: u32, kind: &str, expected: &str) -> Result<(), NetworkError> {
    if version != SCHEMA_VERSION {
        return Err(invalid(&format!("version {version} is not known")));
    }
    if kind != expected {
        return Err(invalid(&format!("the document is not a {expected}")));
    }
    Ok(())
}

/// Where a JSON text is wrong, without quoting any of it.
pub(crate) fn place(error: &serde_json::Error) -> String {
    format!(" (line {}, column {})", error.line(), error.column())
}

fn invalid(detail: &str) -> NetworkError {
    NetworkError::new(NetworkCode::StateInvalid, detail)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::testing::Scratch;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).expect("it exists").permissions().mode() & 0o777
    }

    #[test]
    fn a_file_is_private_and_replaced_as_a_whole() {
        let scratch = Scratch::new("files-replace");
        let directory = scratch.path().join("a").join("b");
        let path = directory.join("state.json");
        assert_eq!(read_optional(&path), Ok(None));

        write_atomic(&path, "first").expect("written");
        write_atomic(&path, "second").expect("replaced");
        assert_eq!(read_optional(&path), Ok(Some("second".to_owned())));
        assert_eq!(mode(&path), FILE_MODE);
        assert_eq!(mode(&directory), DIRECTORY_MODE);

        let names: Vec<String> = fs::read_dir(&directory)
            .expect("listed")
            .map(|entry| {
                let entry = entry.expect("an entry");
                entry.file_name().to_string_lossy().into_owned()
            })
            .collect();
        assert_eq!(names, vec!["state.json".to_owned()]);
    }

    #[test]
    fn a_state_directory_is_locked_by_one_at_a_time() {
        let scratch = Scratch::new("files-lock");
        let directory = scratch.path().join("state");
        let first = StateLock::acquire(&directory).expect("locked");
        assert_eq!(mode(&directory), DIRECTORY_MODE);
        assert_eq!(mode(&directory.join(LOCK_FILE)), FILE_MODE);
        let error = StateLock::acquire(&directory).expect_err("locked already");
        assert_eq!(error.code, NetworkCode::StateInUse);
        drop(first);
        assert!(StateLock::acquire(&directory).is_ok());
    }

    #[test]
    fn a_lock_ends_with_its_value_although_the_file_is_still_open() {
        let scratch = Scratch::new("files-lock-copy");
        let lock = StateLock::acquire(scratch.path()).expect("locked");
        // What a program that is being started has of it.
        let copy = lock.file.try_clone().expect("copied");
        drop(lock);
        let next = StateLock::acquire(scratch.path()).expect("free");
        // The copy that is closed takes nothing from the next one.
        drop(copy);
        assert!(StateLock::acquire(scratch.path()).is_err());
        drop(next);
    }

    #[test]
    fn failures_have_their_codes() {
        let scratch = Scratch::new("files-failures");
        // A directory where a file is expected.
        let error = read_optional(scratch.path()).expect_err("a directory is not read");
        assert_eq!(error.code, NetworkCode::StateUnreadable);
        let error = write_atomic(scratch.path(), "text").expect_err("a directory is not replaced");
        assert_eq!(error.code, NetworkCode::StateUnwritable);
    }

    #[test]
    fn a_parse_error_does_not_quote_the_text() {
        let error = from_document::<u32>("\"very-secret\"").expect_err("not a number");
        assert_eq!(error.code, NetworkCode::StateInvalid);
        assert!(!error.detail.contains("very-secret"), "{}", error.detail);
    }

    #[test]
    fn the_header_is_checked() {
        assert_eq!(check_header(1, "a", "a"), Ok(()));
        assert!(check_header(2, "a", "a").is_err());
        assert!(check_header(1, "b", "a").is_err());
    }
}
