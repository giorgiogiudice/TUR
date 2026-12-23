// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Site packages: a whole site in a directory, to carry on any medium.
//!
//! | In the directory | Content |
//! |---|---|
//! | `site.json` | the signed records that are held, oldest first |
//! | `blobs/…` | every blob of the newest version, as in [`DirStore`] |
//! | `README.txt` | what this is, for a person who finds it |
//!
//! The key of the site is not in it, and neither is the read key of a sealed
//! site: its package holds ciphertext, and is taken in without a key. Whoever
//! has the package can verify all of it from the identifier of the site alone,
//! and [`import`] does, before it takes anything.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::SCHEMA_VERSION;
use crate::blobstore::{BlobStore, DirStore, Pin, PinReason, Pins, Walk};
use crate::codes::{NetworkCode, NetworkError};
use crate::envelope::Envelope;
use crate::files::{
    check_header, create_private_directory, from_document, read_optional, to_document, write_atomic,
};
use crate::sealed::Listing;
use crate::site::{SiteBook, SiteId, SiteRecord, verify_chain};

/// The file with the records.
pub const PACKAGE_FILE: &str = "site.json";

/// The file for people.
pub const PACKAGE_README: &str = "README.txt";

/// The `kind` of the file with the records.
pub const PACKAGE_KIND: &str = "tur-network-site-package";

/// The largest `site.json` that is read, in bytes. A valid one is smaller.
const MAX_PACKAGE_FILE: u64 = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PackageFile {
    schema_version: u32,
    kind: String,
    chain: Vec<Envelope>,
}

/// Writes the newest version of a site to a new or empty directory.
///
/// # Errors
///
/// * [`NetworkCode::SiteUnknown`] if no version is held, or it was withdrawn.
/// * [`NetworkCode::SiteSourceUnreadable`] if the directory is not empty.
/// * [`NetworkCode::BlobMissing`] if a blob is missing or damaged.
/// * [`NetworkCode::StateUnwritable`], [`NetworkCode::StateUnreadable`].
pub fn export(
    store: &dyn BlobStore,
    book: &SiteBook,
    site: &SiteId,
    directory: &Path,
) -> Result<SiteRecord, NetworkError> {
    let Some((record, _)) = book.current(site) else {
        return Err(NetworkError::new(
            NetworkCode::SiteUnknown,
            format!("there is no version of {site} to export"),
        ));
    };
    check_empty(directory)?;
    create_private_directory(directory)?;
    let walk = Walk::of_version(store, record)?;
    if let Some(missing) = walk.first_missing(store) {
        return Err(blob_missing(&missing.to_string()));
    }
    let mut target = DirStore::new(directory);
    for id in &walk.ids {
        let Some(bytes) = store.get(id)? else {
            return Err(blob_missing(&id.to_string()));
        };
        target.put(&bytes)?;
    }
    write_atomic(&directory.join(PACKAGE_README), &readme(record))?;
    // Last of all, so that a package that is not complete is not one.
    let text = to_document(&PackageFile {
        schema_version: SCHEMA_VERSION,
        kind: PACKAGE_KIND.to_owned(),
        chain: book.history(site),
    })?;
    write_atomic(&directory.join(PACKAGE_FILE), &text)?;
    Ok(record.clone())
}

fn blob_missing(id: &str) -> NetworkError {
    NetworkError::new(
        NetworkCode::BlobMissing,
        format!("the blob {id} is missing or damaged"),
    )
}

fn check_empty(directory: &Path) -> Result<(), NetworkError> {
    let refused = |detail: String| NetworkError::new(NetworkCode::SiteSourceUnreadable, detail);
    match fs::read_dir(directory) {
        Ok(mut entries) => {
            if entries.next().is_some() {
                return Err(refused(format!("{} is not empty", directory.display())));
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(refused(format!(
            "cannot read {}: {error}",
            directory.display()
        ))),
    }
}

fn readme(record: &SiteRecord) -> String {
    let content = if record.sealed.is_some() {
        "It holds a sealed site: files that are encrypted. They cannot be read without\n\
         a key, which is not in here. How many there are, and how large, can be guessed.\n\
         The holder of the site's key has signed them."
    } else {
        "It holds public files that the holder of the site's key has published and\n\
         signed."
    };
    format!(
        "This directory is a TUR Network site package: version {} of the site\n\
         \n    {}\n\n\
         {content} Import it with\n\
         \n    tur-network site import <this directory>\n\n\
         Everything in it can be verified from the identifier above alone: site.json\n\
         holds the signed records, and every file under blobs/ is named by its own\n\
         SHA-256 hash. It does not matter who gave you the package, as long as you\n\
         know that the identifier is the right one.\n\n\
         The secret key of the site is not in here.\n",
        record.seq, record.site
    )
}

fn unusable(detail: String) -> NetworkError {
    NetworkError::new(NetworkCode::SitePackageInvalid, detail)
}

/// Verifies a package and takes the site from it: every signature, the chain
/// of the records and every blob, and only then is anything stored. The site
/// is pinned as fetched. The caller writes the book and the pins to the disk.
///
/// # Errors
///
/// * [`NetworkCode::SitePackageInvalid`] if anything is missing or does not
///   verify.
/// * [`NetworkCode::SiteRecordOld`] if a newer version is here already, and
///   the other codes of [`SiteBook::check`].
/// * [`NetworkCode::StateUnwritable`], [`NetworkCode::StateUnreadable`]. Blobs
///   may be stored then, and nothing is pinned.
pub fn import(
    directory: &Path,
    store: &mut dyn BlobStore,
    book: &mut SiteBook,
    pins: &mut Pins,
    now: u64,
) -> Result<SiteRecord, NetworkError> {
    let chain = read_chain(directory)?;
    let records = verify_chain(&chain, now).map_err(|error| unusable(error.to_string()))?;
    let (Some(record), Some(envelope)) = (records.last(), chain.last()) else {
        return Err(unusable("there is no record".to_owned()));
    };
    let (_, standing) = book.check(envelope, now)?;
    if standing == crate::site::Standing::Older {
        return Err(NetworkError::new(
            NetworkCode::SiteRecordOld,
            format!("version {} is older than the one held", record.seq),
        ));
    }

    let source = DirStore::new(directory);
    let walk = Walk::of_version(&source, record)?;
    if let Some(manifest) = walk.unreadable.first() {
        return Err(unusable(format!("the manifest {manifest} is not usable")));
    }
    for id in &walk.ids {
        if source.get(id)?.is_none() {
            return Err(unusable(format!("the blob {id} is missing or damaged")));
        }
    }
    if record.sealed.is_some() {
        let checked = Listing::read(&source, &record.root)
            .and_then(|listing| listing.check_lengths(&source));
        checked.map_err(|error| unusable(error.to_string()))?;
    }
    let mut changed = book.clone();
    changed.insert_chain(&chain, now)?;
    for id in &walk.ids {
        // Read and verified again: the medium may have been changed.
        let Some(bytes) = source.get(id)? else {
            return Err(unusable(format!("the blob {id} is gone")));
        };
        store.put(&bytes)?;
    }
    *book = changed;
    pins.replace(Pin {
        root: record.root,
        reason: PinReason::Fetched { site: record.site },
        since: now,
        sealed: record.sealed.is_some(),
    });
    Ok(record.clone())
}

fn read_chain(directory: &Path) -> Result<Vec<Envelope>, NetworkError> {
    let path = directory.join(PACKAGE_FILE);
    let too_large = fs::metadata(&path).is_ok_and(|metadata| metadata.len() > MAX_PACKAGE_FILE);
    if too_large {
        return Err(unusable(format!("{} is too large", path.display())));
    }
    let Some(text) = read_optional(&path)? else {
        return Err(unusable(format!("{} does not exist", path.display())));
    };
    let file: PackageFile =
        from_document(&text).map_err(|error| unusable(format!("{PACKAGE_FILE}: {error}")))?;
    check_header(file.schema_version, &file.kind, PACKAGE_KIND)
        .map_err(|error| unusable(format!("{PACKAGE_FILE}: {error}")))?;
    Ok(file.chain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blobstore::MemoryStore;
    use crate::content::{ContentId, sha_256};
    use crate::encoding::hex_encode;
    use crate::sealed::{SealedVersion, check_read_key};
    use crate::site::publish;
    use crate::testing::{Scratch, publish_sealed, site_secret};

    const NOW: u64 = 1_800_000_000;

    /// A store and book with two versions of site 1.
    fn published() -> (MemoryStore, SiteBook) {
        let mut store = MemoryStore::new();
        let mut book = SiteBook::default();
        let site = site_secret(1).site_id();
        for text in ["one", "two"] {
            let files = vec![("index.html".to_owned(), text.as_bytes().to_vec())];
            let previous = book.newest(&site).map(|(_, envelope)| envelope.clone());
            let next = publish(
                &mut store,
                &site_secret(1),
                previous.as_ref(),
                files,
                "title",
                NOW,
            );
            book.insert(&next.expect("published").0, NOW)
                .expect("accepted");
        }
        (store, book)
    }

    fn refused(directory: &Path) -> NetworkCode {
        let mut store = MemoryStore::new();
        let mut book = SiteBook::default();
        let mut pins = Pins::default();
        let result = import(directory, &mut store, &mut book, &mut pins, NOW);
        assert_eq!(store.ids(), Ok(Vec::new()));
        assert_eq!(book, SiteBook::default());
        assert_eq!(pins, Pins::default());
        result.expect_err("refused").code
    }

    #[test]
    fn a_site_travels_in_a_directory() {
        let scratch = Scratch::new("package");
        let directory = scratch.path().join("out");
        let (store, book) = published();
        let site = site_secret(1).site_id();
        let exported = export(&store, &book, &site, &directory).expect("exported");
        assert_eq!(exported.seq, 2);
        let readme = fs::read_to_string(directory.join(PACKAGE_README)).expect("read");
        assert!(readme.contains(&site.to_string()), "{readme}");

        let mut other = MemoryStore::new();
        let mut other_book = SiteBook::default();
        let mut pins = Pins::default();
        for _ in 0..2 {
            let imported = import(&directory, &mut other, &mut other_book, &mut pins, NOW);
            assert_eq!(imported, Ok(exported.clone()));
        }
        assert_eq!(other_book.history(&site), book.history(&site));
        assert!(pins.holds(&site, &exported.root));
        let walk = Walk::of(&other, &exported.root).expect("walked");
        assert_eq!(walk.first_missing(&other), None);
        // Only the newest version is in the package.
        assert!(!other.has(&ContentId::of(b"one")));

        // Never on top of something else.
        let again = export(&store, &book, &site, &directory).expect_err("refused");
        assert_eq!(again.code, NetworkCode::SiteSourceUnreadable);
        let unknown = export(
            &store,
            &book,
            &site_secret(2).site_id(),
            &scratch.path().join("b"),
        );
        assert_eq!(unknown.expect_err("refused").code, NetworkCode::SiteUnknown);
    }

    #[test]
    fn a_damaged_package_is_refused_as_a_whole() {
        let scratch = Scratch::new("package-damaged");
        assert_eq!(refused(scratch.path()), NetworkCode::SitePackageInvalid);
        let (store, book) = published();
        let site = site_secret(1).site_id();
        let chunk = ContentId::of(b"two");
        for change in 0..4 {
            let directory = scratch.path().join(change.to_string());
            export(&store, &book, &site, &directory).expect("exported");
            let file = directory.join(PACKAGE_FILE);
            let text = fs::read_to_string(&file).expect("read");
            let name = chunk.to_string();
            let blob = directory.join("blobs").join(&name[3..5]).join(&name);
            match change {
                0 => fs::remove_file(&blob).expect("removed"),
                1 => fs::write(&blob, b"twO").expect("written"),
                2 => fs::write(&file, text.replace("title", "tilte")).expect("written"),
                _ => fs::write(&file, text.replace(PACKAGE_KIND, "other")).expect("written"),
            }
            assert_eq!(refused(&directory), NetworkCode::SitePackageInvalid);
        }
    }

    /// Every byte of every file below a directory, with their names.
    fn bytes_below(directory: &Path) -> Vec<u8> {
        let mut bytes: Vec<u8> = Vec::new();
        for entry in fs::read_dir(directory).expect("listed") {
            let path = entry.expect("an entry").path();
            bytes.extend_from_slice(path.to_string_lossy().as_bytes());
            if path.is_dir() {
                bytes.extend(bytes_below(&path));
            } else {
                bytes.extend(fs::read(&path).expect("read"));
            }
        }
        bytes
    }

    #[test]
    fn a_package_of_a_sealed_site_has_no_key_and_imports_without_one() {
        let scratch = Scratch::new("package-sealed");
        let directory = scratch.path().join("out");
        let content: &[u8] = b"what is in the private file";
        let files: [(&str, &[u8]); 2] = [("private-path.txt", content), ("other-path.txt", b"")];
        let mut store = MemoryStore::new();
        let (envelope, record, key) = publish_sealed(&mut store, 1, &files, "private title");
        let mut book = SiteBook::default();
        book.insert(&envelope, NOW).expect("accepted");
        let exported = export(&store, &book, &record.site, &directory);
        assert_eq!(exported, Ok(record.clone()));
        let readme = fs::read_to_string(directory.join(PACKAGE_README)).expect("read");
        assert!(readme.contains("sealed") && !readme.contains("public files"));

        let bytes = bytes_below(&directory);
        let digits = hex_encode(key.as_bytes());
        let hash = sha_256(&[content]);
        let secrets: [&[u8]; 7] = [
            key.as_bytes(),
            digits.as_bytes(),
            b"private-path",
            b"other-path",
            b"private title",
            content,
            &hash,
        ];
        for (number, secret) in secrets.into_iter().enumerate() {
            let found = bytes.windows(secret.len()).any(|part| part == secret);
            assert!(!found, "{number}");
        }

        let mut other = MemoryStore::new();
        let mut other_book = SiteBook::default();
        let mut pins = Pins::default();
        let imported = import(&directory, &mut other, &mut other_book, &mut pins, NOW);
        assert_eq!(imported, Ok(record.clone()));
        let pin = pins.iter().next().expect("a pin");
        assert!(pin.sealed && pin.root == record.root);
        assert_eq!(other.ids(), store.ids());
        // It is complete: with the key, it can be read.
        assert_eq!(check_read_key(&record, &key), Ok(()));
        let version = SealedVersion::open(&other, &record, &key).expect("opened");
        assert_eq!(version.title(), "private title");
        assert_eq!(version.verify(&other), Ok(()));

        // Without one of its blobs it is refused as a whole.
        let blobs = directory.join("blobs");
        let group = fs::read_dir(&blobs).expect("listed").next();
        fs::remove_dir_all(group.expect("one").expect("an entry").path()).expect("removed");
        assert_eq!(refused(&directory), NetworkCode::SitePackageInvalid);
    }

    #[test]
    fn an_older_package_brings_nothing_back() {
        let scratch = Scratch::new("package-old");
        let (store, book) = published();
        let site = site_secret(1).site_id();
        let mut older = SiteBook::default();
        older
            .insert(&book.history(&site)[0], NOW)
            .expect("accepted");
        export(&store, &older, &site, scratch.path()).expect("exported");
        let mut target = store.clone();
        let mut newer = book.clone();
        let mut pins = Pins::default();
        let result = import(scratch.path(), &mut target, &mut newer, &mut pins, NOW);
        assert_eq!(
            result.expect_err("refused").code,
            NetworkCode::SiteRecordOld
        );
        assert_eq!(newer, book);
    }
}
