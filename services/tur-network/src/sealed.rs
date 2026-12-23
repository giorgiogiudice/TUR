// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Sealed sites: sites that hosts keep without being able to read them.
//!
//! **An experiment, for test data only** (see [`crate::seal`]).
//!
//! ```text
//! signed record ─▶ SealedRoot ─┬─▶ head (encrypted) ─▶ manifest (encrypted, in chunks)
//!                              └─▶ SealedList … ─▶ every chunk, with its length
//! ```
//!
//! A **host** follows the lower path only. The lists name every chunk by the
//! hash of its ciphertext, sorted, so a host can fetch, count, audit, withdraw
//! and pack a site, and learns how much there is and nothing else. A
//! **reader** goes along both. The upper one begins with the read key and ends
//! at the paths, titles and keys of the chunks.
//!
//! What is behind the root is signed for by the publisher, because the root is
//! in the record. So whatever is wrong there is the publisher's fault, and
//! never that of the node it came from. **No error of this module quotes a
//! path, a title or a key**: errors are logged.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::blobstore::BlobStore;
use crate::codes::{NetworkCode, NetworkError};
use crate::content::{
    CHUNK_SIZE, ContentId, MAX_BLOB, MAX_FILE_CHUNKS, MAX_FILE_SIZE, MAX_SITE_SIZE,
    MAX_TREE_ENTRIES, is_media_type, media_type_for, validate_path,
};
use crate::encoding::{hex_decode_array, hex_encode};
use crate::envelope::Envelope;
use crate::files::{DIRECTORY_MODE, FILE_MODE, place};
use crate::seal::{
    ChunkKey, ChunkSealer, EpochKeys, Generation, HEAD_SIZE, ReadKey, TAG_LEN, is_sealed_len,
    open_chunk, sealed_len,
};
use crate::sealkeys::{SealedKeys, SealedSites};
use crate::site::{
    SEALED_VERSION, SealedPart, SiteId, SiteRecord, SiteSecret, clean_title, next_number,
    read_chunk, sign_record,
};

/// The most entries of one list. Every list but the last has exactly as many.
pub const MAX_LIST_ENTRIES: usize = 8192;

/// The most lists of one version.
pub const MAX_LISTS: usize = 16;

/// The largest sealed manifest, in bytes before it is sealed.
pub const MAX_SEALED_MANIFEST: usize = 16 * 1024 * 1024;

const ROOT_KIND: &str = "sealed-root";
const LIST_KIND: &str = "sealed-list";
const HEAD_KIND: &str = "sealed-head";
const MANIFEST_KIND: &str = "sealed-manifest";

fn malformed(detail: impl Into<String>) -> NetworkError {
    NetworkError::new(NetworkCode::SealFormInvalid, detail)
}

fn missing(id: &ContentId) -> NetworkError {
    NetworkError::new(
        NetworkCode::BlobMissing,
        format!("the blob {id} is missing or damaged"),
    )
}

fn load(store: &dyn BlobStore, id: &ContentId) -> Result<Vec<u8>, NetworkError> {
    store.get(id)?.ok_or_else(|| missing(id))
}

fn to_text<T: Serialize>(value: &T) -> Result<Vec<u8>, NetworkError> {
    serde_json::to_vec(value)
        .map_err(|error| malformed(format!("cannot be written as JSON{}", place(&error))))
}

fn from_text<'a, T: Deserialize<'a>>(bytes: &'a [u8], what: &str) -> Result<T, NetworkError> {
    serde_json::from_slice(bytes)
        .map_err(|error| malformed(format!("not a sealed {what}{}", place(&error))))
}

fn check_kind(version: u32, kind: &str, expected: &str) -> Result<(), NetworkError> {
    if version != SEALED_VERSION || kind != expected {
        return Err(malformed(format!("not a {expected} of version 1")));
    }
    Ok(())
}

/// How many pieces some bytes are cut into.
fn piece_count(size: u64) -> u64 {
    size.div_ceil(CHUNK_SIZE as u64)
}

/// How long the piece at this position is. Zero if there is none.
fn piece_len(size: u64, position: usize) -> usize {
    let start = (position as u64).saturating_mul(CHUNK_SIZE as u64);
    // At most the size of a chunk, so it fits.
    size.saturating_sub(start).min(CHUNK_SIZE as u64) as usize
}

// ----- What a host reads --------------------------------------------------

/// The root of a sealed version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedRoot {
    /// The sealed head.
    pub head: ContentId,
    /// The [`SealedList`]s, in order.
    pub lists: Vec<ContentId>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RootFile {
    v: u32,
    kind: String,
    head: ContentId,
    lists: Vec<ContentId>,
    /// Always `null` in this version, and it has to be there.
    wraps: (),
}

impl SealedRoot {
    /// The bytes to store.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SealFormInvalid`] if there is no list or there are more
    /// than [`MAX_LISTS`].
    pub fn to_bytes(&self) -> Result<Vec<u8>, NetworkError> {
        self.validate()?;
        to_text(&RootFile {
            v: SEALED_VERSION,
            kind: ROOT_KIND.to_owned(),
            head: self.head,
            lists: self.lists.clone(),
            wraps: (),
        })
    }

    /// Reads the bytes of a root strictly.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SealFormInvalid`].
    pub fn from_bytes(bytes: &[u8]) -> Result<SealedRoot, NetworkError> {
        let file: RootFile = from_text(bytes, "root")?;
        check_kind(file.v, &file.kind, ROOT_KIND)?;
        let root = SealedRoot {
            head: file.head,
            lists: file.lists,
        };
        root.validate()?;
        Ok(root)
    }

    fn validate(&self) -> Result<(), NetworkError> {
        if self.lists.is_empty() || self.lists.len() > MAX_LISTS {
            return Err(malformed(format!(
                "a root with {} lists, 1 to {MAX_LISTS} are possible",
                self.lists.len()
            )));
        }
        Ok(())
    }
}

/// Some of the sealed chunks of a version: what they are called and how long
/// they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedList {
    /// The chunks, rising by the bytes of their identifiers.
    pub blobs: Vec<(ContentId, u64)>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListFile {
    v: u32,
    kind: String,
    blobs: Vec<(ContentId, u64)>,
}

impl SealedList {
    /// The bytes to store.
    ///
    /// # Errors
    ///
    /// Those of [`SealedList::from_bytes`].
    pub fn to_bytes(&self) -> Result<Vec<u8>, NetworkError> {
        self.validate()?;
        to_text(&ListFile {
            v: SEALED_VERSION,
            kind: LIST_KIND.to_owned(),
            blobs: self.blobs.clone(),
        })
    }

    /// Reads the bytes of a list strictly.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SealLengthInvalid`] for a length that no padding gives,
    /// and [`NetworkCode::SealFormInvalid`] for the rest.
    pub fn from_bytes(bytes: &[u8]) -> Result<SealedList, NetworkError> {
        let file: ListFile = from_text(bytes, "list")?;
        check_kind(file.v, &file.kind, LIST_KIND)?;
        let list = SealedList { blobs: file.blobs };
        list.validate()?;
        Ok(list)
    }

    fn validate(&self) -> Result<(), NetworkError> {
        if self.blobs.is_empty() || self.blobs.len() > MAX_LIST_ENTRIES {
            return Err(malformed(format!(
                "a list with {} chunks, 1 to {MAX_LIST_ENTRIES} are possible",
                self.blobs.len()
            )));
        }
        let mut before: Option<&ContentId> = None;
        for (id, len) in &self.blobs {
            if before.is_some_and(|before| before >= id) {
                return Err(malformed("a list is not sorted or names a chunk twice"));
            }
            before = Some(id);
            if !is_sealed_len(*len) {
                return Err(NetworkError::new(
                    NetworkCode::SealLengthInvalid,
                    format!("a chunk of {len} bytes"),
                ));
            }
        }
        Ok(())
    }

    /// Checks a list for its place among the lists of a version. `last` says
    /// whether it is the last one.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SealFormInvalid`] if it is not full and not the last.
    pub fn check_place(&self, last: bool) -> Result<(), NetworkError> {
        if !last && self.blobs.len() != MAX_LIST_ENTRIES {
            return Err(malformed("a list that is not the last one is not full"));
        }
        Ok(())
    }

    /// Checks that this list goes on behind another one.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SealFormInvalid`].
    pub fn check_after(&self, before: &SealedList) -> Result<(), NetworkError> {
        match (before.blobs.last(), self.blobs.first()) {
            (Some((last, _)), Some((first, _))) if last < first => Ok(()),
            _ => Err(malformed("two lists are not in order or overlap")),
        }
    }
}

/// Everything a host knows of a sealed version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// The root it was read from.
    pub root: ContentId,
    /// The sealed head.
    pub head: ContentId,
    /// The lists, in order.
    pub lists: Vec<ContentId>,
    /// Every sealed chunk with its length.
    pub blobs: BTreeMap<ContentId, u64>,
}

impl Listing {
    /// Reads the root and the lists of a version. No key is needed.
    ///
    /// # Errors
    ///
    /// * [`NetworkCode::BlobMissing`] if one of them is not in the store.
    /// * [`NetworkCode::SealFormInvalid`], [`NetworkCode::SealLengthInvalid`].
    /// * [`NetworkCode::StateUnreadable`].
    pub fn read(store: &dyn BlobStore, root: &ContentId) -> Result<Listing, NetworkError> {
        let parsed = SealedRoot::from_bytes(&load(store, root)?)?;
        let mut blobs: BTreeMap<ContentId, u64> = BTreeMap::new();
        let mut before: Option<SealedList> = None;
        for (position, id) in parsed.lists.iter().enumerate() {
            let list = SealedList::from_bytes(&load(store, id)?)?;
            list.check_place(position + 1 == parsed.lists.len())?;
            if let Some(before) = &before {
                list.check_after(before)?;
            }
            blobs.extend(list.blobs.iter().copied());
            before = Some(list);
        }
        Ok(Listing {
            root: *root,
            head: parsed.head,
            lists: parsed.lists,
            blobs,
        })
    }

    /// Compares the length of the head and of every chunk with what is in the
    /// store.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::BlobMissing`] if one is not there,
    /// [`NetworkCode::SealFormInvalid`] if one has another length.
    pub fn check_lengths(&self, store: &dyn BlobStore) -> Result<(), NetworkError> {
        let head = (&self.head, HEAD_SIZE as u64);
        let chunks = self.blobs.iter().map(|(id, len)| (id, *len));
        for (id, expected) in std::iter::once(head).chain(chunks) {
            let len = store.size_of(id).ok_or_else(|| missing(id))?;
            check_len(len, expected)?;
        }
        Ok(())
    }
}

/// Compares the length of a blob with the one its list gives.
pub(crate) fn check_len(len: u64, expected: u64) -> Result<(), NetworkError> {
    if len != expected {
        return Err(malformed(format!(
            "a sealed blob has {len} bytes, and it should have {expected}"
        )));
    }
    Ok(())
}

// ----- What a reader reads ------------------------------------------------

/// The chunks of some bytes, with the keys to them.
type Pieces = Vec<(ContentId, ChunkKey)>;

/// One file of a sealed site. Its debug form shows neither the path nor a key.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealedFile {
    path: String,
    size: u64,
    media_type: String,
    chunks: Pieces,
}

impl fmt::Debug for SealedFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SealedFile({} bytes)", self.size)
    }
}

impl SealedFile {
    /// The path below the root of the site.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The size, in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// What it is, for example `text/html`.
    pub fn media_type(&self) -> &str {
        &self.media_type
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestFile {
    v: u32,
    kind: String,
    files: Vec<SealedFile>,
}

/// Where the manifest of a version is, and how to open it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestPlace {
    size: u64,
    chunks: Pieces,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HeadFile {
    v: u32,
    kind: String,
    site: SiteId,
    seq: u64,
    epoch: u64,
    #[serde(rename = "gen")]
    generation: Generation,
    title: String,
    manifest: ManifestPlace,
}

fn manifest_bytes(files: Vec<SealedFile>) -> Result<Zeroizing<Vec<u8>>, NetworkError> {
    let file = ManifestFile {
        v: SEALED_VERSION,
        kind: MANIFEST_KIND.to_owned(),
        files,
    };
    let bytes = Zeroizing::new(to_text(&file)?);
    if bytes.len() > MAX_SEALED_MANIFEST {
        return Err(NetworkError::new(
            NetworkCode::SiteTooLarge,
            format!(
                "the list of files has {} bytes, the limit is {MAX_SEALED_MANIFEST}",
                bytes.len()
            ),
        ));
    }
    Ok(bytes)
}

/// Reads the text of a manifest strictly. Whether its chunks are in the lists
/// is not checked here.
fn manifest_files(bytes: &[u8]) -> Result<Vec<SealedFile>, NetworkError> {
    let manifest: ManifestFile = from_text(bytes, "manifest")?;
    check_kind(manifest.v, &manifest.kind, MANIFEST_KIND)?;
    check_files(&manifest.files)?;
    Ok(manifest.files)
}

fn check_files(files: &[SealedFile]) -> Result<(), NetworkError> {
    if files.len() > MAX_TREE_ENTRIES {
        return Err(malformed(format!("a manifest of {} files", files.len())));
    }
    let mut total: u64 = 0;
    let mut before: Option<&SealedFile> = None;
    for file in files {
        if validate_path(&file.path).is_err() {
            return Err(malformed("a path in the manifest is not usable"));
        }
        if before.is_some_and(|before| before.path.as_bytes() >= file.path.as_bytes()) {
            return Err(malformed("the files are not sorted or one is there twice"));
        }
        before = Some(file);
        if !is_media_type(&file.media_type) {
            return Err(malformed("a media type is not usable"));
        }
        if file.size > MAX_FILE_SIZE || file.chunks.len() as u64 != piece_count(file.size) {
            return Err(malformed("the chunks of a file do not make its size"));
        }
        total = total.saturating_add(file.size);
    }
    if total > MAX_SITE_SIZE {
        return Err(malformed("the files are above the limit for a site"));
    }
    Ok(())
}

/// Checks that every piece has a chunk of the right length in the lists.
fn check_pieces(
    listing: &Listing,
    size: u64,
    pieces: &[(ContentId, ChunkKey)],
) -> Result<(), NetworkError> {
    for (position, (id, _)) in pieces.iter().enumerate() {
        let expected = sealed_len(piece_len(size, position));
        if expected.is_none() || listing.blobs.get(id).copied() != expected {
            return Err(malformed(
                "a chunk is not in the lists, or has another length there",
            ));
        }
    }
    Ok(())
}

/// Opens the pieces of something one after the other.
fn open_pieces(
    store: &dyn BlobStore,
    size: u64,
    pieces: &[(ContentId, ChunkKey)],
    mut each: impl FnMut(&[u8]) -> Result<(), NetworkError>,
) -> Result<(), NetworkError> {
    for (position, (id, key)) in pieces.iter().enumerate() {
        let piece = open_chunk(&load(store, id)?, key, piece_len(size, position))?;
        each(&piece)?;
    }
    Ok(())
}

/// Whether a read key is the one that a signed record commits to.
///
/// # Errors
///
/// [`NetworkCode::SealFormInvalid`] if the record is not one of a sealed site,
/// [`NetworkCode::SealKeyWrong`] if the key is another one.
pub fn check_read_key(record: &SiteRecord, key: &ReadKey) -> Result<(), NetworkError> {
    let Some(sealed) = &record.sealed else {
        return Err(malformed("the site is not sealed"));
    };
    // The commitment is public, so how long comparing takes tells nothing.
    let commitment = key.commitment(&record.site, sealed.epoch);
    if hex_decode_array::<32>(&sealed.commit) != Some(commitment) {
        return Err(NetworkError::new(
            NetworkCode::SealKeyWrong,
            format!(
                "the key does not fit version {} of {}",
                record.seq, record.site
            ),
        ));
    }
    Ok(())
}

/// A sealed version that was opened with its read key. Its debug form shows
/// nothing of what is in it.
#[derive(Clone)]
pub struct SealedVersion {
    title: String,
    files: Vec<SealedFile>,
    content: SealedContent,
}

impl fmt::Debug for SealedVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SealedVersion({} files)", self.files.len())
    }
}

impl SealedVersion {
    /// Opens the head and the manifest of a version, and checks every rule for
    /// them. The files are not read.
    ///
    /// The key is compared with the record first. A wrong one decrypts nothing.
    ///
    /// # Errors
    ///
    /// * Those of [`check_read_key`] and [`Listing::read`].
    /// * [`NetworkCode::SealNotOpened`] if the head or a part of the manifest
    ///   does not open.
    /// * [`NetworkCode::SealFormInvalid`] if they break a rule or contradict
    ///   the record or the lists.
    pub fn open(
        store: &dyn BlobStore,
        record: &SiteRecord,
        key: &ReadKey,
    ) -> Result<SealedVersion, NetworkError> {
        check_read_key(record, key)?;
        let epoch = record.sealed.as_ref().map_or(0, |sealed| sealed.epoch);
        let listing = Listing::read(store, &record.root)?;
        let keys = EpochKeys::new(key, &record.site, epoch);
        let text = keys.open_head(record.seq, &load(store, &listing.head)?)?;
        let head: HeadFile = from_text(&text, "head")?;
        check_kind(head.v, &head.kind, HEAD_KIND)?;
        if head.site != record.site || head.seq != record.seq || head.epoch != epoch {
            return Err(malformed(
                "the head is one of another site, version or epoch",
            ));
        }
        if clean_title(&head.title) != head.title {
            return Err(malformed("the title is not usable"));
        }
        let place = head.manifest;
        if place.size == 0
            || place.size > MAX_SEALED_MANIFEST as u64
            || place.chunks.len() as u64 != piece_count(place.size)
        {
            return Err(malformed("the manifest has no possible size"));
        }
        check_pieces(&listing, place.size, &place.chunks)?;
        // At most 64 pieces, as the size was compared with the limit.
        let mut text: Zeroizing<Vec<u8>> =
            Zeroizing::new(Vec::with_capacity(place.chunks.len() * CHUNK_SIZE));
        open_pieces(store, place.size, &place.chunks, |piece| {
            text.extend_from_slice(piece);
            Ok(())
        })?;
        let files = manifest_files(&text)?;
        for file in &files {
            check_pieces(&listing, file.size, &file.chunks)?;
        }
        Ok(SealedVersion {
            title: head.title,
            files,
            content: SealedContent {
                generation: head.generation,
                manifest: place,
                lists: listing.lists,
            },
        })
    }

    /// Whether giving up a version would take something from who holds its key.
    /// It would if the version opens, and also if its head, its lists or its
    /// manifest are missing or damaged or cannot be read now: then the key is
    /// as good as before, and what is missing can be fetched again. It would not
    /// if everything is here and does not open.
    pub(crate) fn is_worth_keeping(
        store: &dyn BlobStore,
        record: &SiteRecord,
        key: &ReadKey,
    ) -> bool {
        match SealedVersion::open(store, record, key) {
            Ok(_) => true,
            Err(error) => matches!(
                error.code,
                NetworkCode::BlobMissing | NetworkCode::StateUnreadable
            ),
        }
    }

    /// The title.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The files, sorted by their paths.
    pub fn files(&self) -> &[SealedFile] {
        &self.files
    }

    /// The file with exactly this path.
    pub fn find(&self, path: &str) -> Option<&SealedFile> {
        self.files.iter().find(|file| file.path == path)
    }

    /// What was sealed, to sign it once more as another version: only the
    /// publisher can, and it needs no files for that.
    pub fn content(&self) -> &SealedContent {
        &self.content
    }

    /// Writes one file out, piece by piece. Every piece is verified before it
    /// is written.
    ///
    /// # Errors
    ///
    /// * [`NetworkCode::BlobMissing`], [`NetworkCode::SealNotOpened`]. A part
    ///   of the file may be written then.
    /// * [`NetworkCode::StateUnwritable`] if writing fails.
    pub fn read_file(
        &self,
        store: &dyn BlobStore,
        file: &SealedFile,
        out: &mut dyn Write,
    ) -> Result<(), NetworkError> {
        open_pieces(store, file.size, &file.chunks, |piece| {
            out.write_all(piece).map_err(|error| {
                NetworkError::new(
                    NetworkCode::StateUnwritable,
                    format!("cannot write a file of a sealed site: {error}"),
                )
            })
        })
    }

    /// Opens every chunk of every file, and keeps nothing.
    ///
    /// # Errors
    ///
    /// Those of [`SealedVersion::read_file`].
    pub fn verify(&self, store: &dyn BlobStore) -> Result<(), NetworkError> {
        for file in &self.files {
            open_pieces(store, file.size, &file.chunks, |_| Ok(()))?;
        }
        Ok(())
    }

    /// Writes all files into a new directory that only its owner can enter.
    /// **The files leave the protection there.**
    ///
    /// # Errors
    ///
    /// * [`NetworkCode::StateUnwritable`] if the directory exists or cannot be
    ///   written.
    /// * Those of [`SealedVersion::read_file`]. The directory is removed again
    ///   then.
    pub fn extract(&self, store: &dyn BlobStore, directory: &Path) -> Result<(), NetworkError> {
        let unwritable = |error: std::io::Error| {
            NetworkError::new(
                NetworkCode::StateUnwritable,
                format!("cannot write below {}: {error}", directory.display()),
            )
        };
        // Not one that is there: somebody else might be able to enter it.
        DirBuilder::new()
            .mode(DIRECTORY_MODE)
            .create(directory)
            .map_err(unwritable)?;
        let write_all = || -> Result<(), NetworkError> {
            for file in &self.files {
                // The rules for paths keep it below the directory.
                let path = directory.join(&file.path);
                if let Some(parent) = path.parent() {
                    DirBuilder::new()
                        .recursive(true)
                        .mode(DIRECTORY_MODE)
                        .create(parent)
                        .map_err(unwritable)?;
                }
                let mut target = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(FILE_MODE)
                    .open(&path)
                    .map_err(unwritable)?;
                self.read_file(store, file, &mut target)?;
            }
            Ok(())
        };
        let result = write_all();
        if result.is_err() {
            // It was created above, so nothing of anybody else is in it.
            let _ = fs::remove_dir_all(directory);
        }
        result
    }
}

// ----- What a publisher writes --------------------------------------------

/// The files of a version, sealed and stored, before the version has a number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedContent {
    generation: Generation,
    manifest: ManifestPlace,
    lists: Vec<ContentId>,
}

/// Seals the files of a site and stores them, one chunk at a time.
pub struct SealedBuilder {
    sealer: ChunkSealer,
    files: Vec<SealedFile>,
    blobs: BTreeMap<ContentId, u64>,
}

impl SealedBuilder {
    /// A builder for a version of the site with this key. The generation is
    /// the one in [`SealedSites`]: with another one every chunk is new to every
    /// host.
    pub fn new(secret: &SiteSecret, generation: &Generation) -> SealedBuilder {
        SealedBuilder {
            sealer: ChunkSealer::new(secret, generation),
            files: Vec::new(),
            blobs: BTreeMap::new(),
        }
    }

    /// Seals and stores one file, reading it to its end. Never more than one
    /// chunk is held in memory.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SitePathInvalid`], [`NetworkCode::FileTooLarge`],
    /// [`NetworkCode::SiteTooLarge`], [`NetworkCode::SiteSourceUnreadable`] and
    /// those of [`BlobStore::put`].
    pub fn add_file(
        &mut self,
        store: &mut dyn BlobStore,
        path: &str,
        source: &mut dyn Read,
    ) -> Result<(), NetworkError> {
        validate_path(path)?;
        if self.files.len() >= MAX_TREE_ENTRIES {
            return Err(NetworkError::new(
                NetworkCode::SiteTooLarge,
                format!("more than {MAX_TREE_ENTRIES} files"),
            ));
        }
        let mut chunks: Pieces = Vec::new();
        let mut size: u64 = 0;
        // With room for the tag, so that no copy of a piece is left behind.
        let room = CHUNK_SIZE + 4 * TAG_LEN;
        let mut buffer: Zeroizing<Vec<u8>> = Zeroizing::new(Vec::with_capacity(room));
        loop {
            read_chunk(source, &mut buffer).map_err(|error| {
                NetworkError::new(
                    NetworkCode::SiteSourceUnreadable,
                    format!("cannot read {path:?}: {error}"),
                )
            })?;
            let len = buffer.len();
            if len == 0 {
                break;
            }
            if chunks.len() >= MAX_FILE_CHUNKS {
                return Err(NetworkError::new(
                    NetworkCode::FileTooLarge,
                    format!("{path:?} has more than {MAX_FILE_SIZE} bytes"),
                ));
            }
            size = size.saturating_add(len as u64);
            chunks.push(self.add_piece(store, &mut buffer)?);
            if len < CHUNK_SIZE {
                break;
            }
        }
        self.files.push(SealedFile {
            path: path.to_owned(),
            size,
            media_type: media_type_for(path).to_owned(),
            chunks,
        });
        Ok(())
    }

    /// Seals and stores one file whose bytes are in memory.
    ///
    /// # Errors
    ///
    /// Those of [`SealedBuilder::add_file`].
    pub fn add_bytes(
        &mut self,
        store: &mut dyn BlobStore,
        path: &str,
        bytes: &[u8],
    ) -> Result<(), NetworkError> {
        let mut source: &[u8] = bytes;
        self.add_file(store, path, &mut source)
    }

    /// Seals a piece in place, stores it and notes it for the lists.
    fn add_piece(
        &mut self,
        store: &mut dyn BlobStore,
        buffer: &mut Vec<u8>,
    ) -> Result<(ContentId, ChunkKey), NetworkError> {
        let (id, key) = self.sealer.seal(buffer)?;
        store.put(buffer)?;
        self.blobs.insert(id, buffer.len() as u64);
        Ok((id, key))
    }

    /// Seals some text that is longer than a piece.
    fn add_text(
        &mut self,
        store: &mut dyn BlobStore,
        text: &[u8],
    ) -> Result<ManifestPlace, NetworkError> {
        let mut chunks: Pieces = Vec::new();
        for piece in text.chunks(CHUNK_SIZE) {
            let room = CHUNK_SIZE + TAG_LEN;
            let mut buffer: Zeroizing<Vec<u8>> = Zeroizing::new(Vec::with_capacity(room));
            buffer.extend_from_slice(piece);
            chunks.push(self.add_piece(store, &mut buffer)?);
        }
        Ok(ManifestPlace {
            size: text.len() as u64,
            chunks,
        })
    }

    /// Seals and stores the list of the files, and stores the lists for the
    /// hosts.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SealFormInvalid`] if a path was added twice,
    /// [`NetworkCode::SiteTooLarge`] above a limit, and those of
    /// [`BlobStore::put`].
    pub fn finish(mut self, store: &mut dyn BlobStore) -> Result<SealedContent, NetworkError> {
        let mut files = std::mem::take(&mut self.files);
        files.sort_by(|one, other| one.path.as_bytes().cmp(other.path.as_bytes()));
        check_files(&files)?;
        let text = manifest_bytes(files)?;
        let manifest = self.add_text(store, &text)?;
        let lists = store_lists(store, &self.blobs)?;
        Ok(SealedContent {
            generation: self.sealer.generation().clone(),
            manifest,
            lists,
        })
    }
}

/// Writes the lists of a version. A map is sorted as they have to be.
fn store_lists(
    store: &mut dyn BlobStore,
    blobs: &BTreeMap<ContentId, u64>,
) -> Result<Vec<ContentId>, NetworkError> {
    let blobs: Vec<(ContentId, u64)> = blobs.iter().map(|(id, len)| (*id, *len)).collect();
    if blobs.len() > MAX_LIST_ENTRIES * MAX_LISTS {
        return Err(NetworkError::new(
            NetworkCode::SiteTooLarge,
            format!("{} different chunks", blobs.len()),
        ));
    }
    let mut lists: Vec<ContentId> = Vec::new();
    for part in blobs.chunks(MAX_LIST_ENTRIES) {
        let list = SealedList {
            blobs: part.to_vec(),
        };
        lists.push(store.put(&list.to_bytes()?)?);
    }
    Ok(lists)
}

/// Seals and stores the head of the version with this number, and stores the
/// root above it.
fn store_root(
    store: &mut dyn BlobStore,
    keys: &EpochKeys,
    seq: u64,
    head: &HeadFile,
    lists: &[ContentId],
) -> Result<ContentId, NetworkError> {
    let text = Zeroizing::new(to_text(head)?);
    let head = store.put(&keys.seal_head(seq, &text)?)?;
    let root = SealedRoot {
        head,
        lists: lists.to_vec(),
    };
    store.put(&root.to_bytes()?)
}

/// Signs the next version of a sealed site, whose files are sealed and stored
/// already.
///
/// The read key and its epoch are those that [`crate::SealedCommand::Prepare`]
/// has made and **stored**: a version whose key is lost can be read by nobody.
/// Nothing is pinned here; [`crate::Command::PublishedSite`] does that.
///
/// # Errors
///
/// * [`NetworkCode::SealKeyMissing`] if no key is prepared for this version.
/// * [`NetworkCode::SealFormInvalid`] if the files were sealed under another
///   generation than the one in `sites`, and as in [`SealedRoot`].
/// * Those of [`SiteRecord::open`] for the previous record,
///   [`NetworkCode::SealHistoryInvalid`] if it is one of an open site, and
///   those of [`BlobStore::put`].
#[allow(clippy::too_many_arguments)]
pub fn sign_sealed_version(
    store: &mut dyn BlobStore,
    secret: &SiteSecret,
    sites: &SealedSites,
    keys: &SealedKeys,
    previous: Option<&Envelope>,
    content: &SealedContent,
    title: &str,
    now: u64,
) -> Result<(Envelope, SiteRecord), NetworkError> {
    let site = secret.site_id();
    let (_, newest) = next_number(&site, previous)?;
    let prepared = sites.publishing_key(&site, keys, newest.as_ref());
    let (Some(entry), Some((epoch, key))) = (sites.get(&site), prepared) else {
        return Err(NetworkError::new(
            NetworkCode::SealKeyMissing,
            format!("no read key is prepared for the next version of {site}"),
        ));
    };
    if *entry.generation() != content.generation {
        return Err(malformed("the files were sealed for another generation"));
    }
    sign_with_key(store, secret, (epoch, key), previous, content, title, now)
}

fn sign_with_key(
    store: &mut dyn BlobStore,
    secret: &SiteSecret,
    (epoch, key): (u64, &ReadKey),
    previous: Option<&Envelope>,
    content: &SealedContent,
    title: &str,
    now: u64,
) -> Result<(Envelope, SiteRecord), NetworkError> {
    let site = secret.site_id();
    let (seq, _) = next_number(&site, previous)?;
    let keys = EpochKeys::new(key, &site, epoch);
    let head = HeadFile {
        v: SEALED_VERSION,
        kind: HEAD_KIND.to_owned(),
        site,
        seq,
        epoch,
        generation: content.generation.clone(),
        title: clean_title(title),
        manifest: content.manifest.clone(),
    };
    let root = store_root(store, &keys, seq, &head, &content.lists)?;
    let part = SealedPart {
        v: SEALED_VERSION,
        epoch,
        commit: hex_encode(&keys.commitment()),
    };
    sign_record(secret, previous, root, "", Some(part), now)
}

/// The largest list is stored as one blob.
const _: () = assert!(MAX_LIST_ENTRIES * 72 + 64 < MAX_BLOB);

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::os::unix::fs::PermissionsExt;

    use serde_json::Value;

    use super::*;
    use crate::blobstore::{MemoryStore, Walk};
    use crate::testing::{Scratch, sealed_secret, site_secret};

    const NOW: u64 = 1_800_000_000;

    fn generation(number: u8) -> Generation {
        Generation::from_bytes([number; 16])
    }

    fn read_key(number: u8) -> ReadKey {
        ReadKey::from_bytes([number; 32])
    }

    /// Bytes that differ from chunk to chunk and do not end with a zero.
    fn content(len: usize) -> Vec<u8> {
        (0..len)
            .map(|index| ((index / 7 + index * index) % 251) as u8 | 1)
            .collect()
    }

    fn seal_files(
        store: &mut MemoryStore,
        generation: &Generation,
        files: &[(&str, Vec<u8>)],
    ) -> SealedContent {
        let mut builder = SealedBuilder::new(&sealed_secret(1), generation);
        for (path, bytes) in files {
            builder.add_bytes(store, path, bytes).expect("added");
        }
        builder.finish(store).expect("finished")
    }

    /// Signs the first version of site 1 in epoch 1 with read key 1.
    fn sign(store: &mut MemoryStore, content: &SealedContent, title: &str) -> SiteRecord {
        let key = read_key(1);
        let signed = sign_with_key(
            store,
            &sealed_secret(1),
            (1, &key),
            None,
            content,
            title,
            NOW,
        );
        signed.expect("signed").1
    }

    fn read(store: &MemoryStore, version: &SealedVersion, path: &str) -> Vec<u8> {
        let file = version.find(path).expect("a file");
        let mut bytes: Vec<u8> = Vec::new();
        version
            .read_file(store, file, &mut bytes)
            .expect("the file is read");
        assert_eq!(bytes.len() as u64, file.size());
        bytes
    }

    fn code<T>(result: Result<T, NetworkError>) -> NetworkCode {
        match result {
            Ok(_) => panic!("it was accepted"),
            Err(error) => error.code,
        }
    }

    fn blobs(store: &MemoryStore, record: &SiteRecord) -> BTreeSet<ContentId> {
        let listing = Listing::read(store, &record.root).expect("listed");
        listing.blobs.into_keys().collect()
    }

    #[test]
    fn a_sealed_site_reads_back_byte_for_byte() {
        let mut sizes: Vec<usize> = vec![0, 1, 4095, 4096, 4097];
        // Each step of the padding of one size, and the chunk boundaries.
        for step in 1..=8 {
            sizes.extend([8192 + step * 512, 8193 + step * 512]);
        }
        sizes.extend([CHUNK_SIZE - 1, CHUNK_SIZE, CHUNK_SIZE + 1]);
        sizes.extend([2 * CHUNK_SIZE, 3 * CHUNK_SIZE + 5]);
        let named: Vec<(String, Vec<u8>)> = sizes
            .iter()
            .map(|size| (format!("dir/{size}.txt"), content(*size)))
            .collect();
        let files: Vec<(&str, Vec<u8>)> = named
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.clone()))
            .collect();
        let mut store = MemoryStore::new();
        let sealed = seal_files(&mut store, &generation(1), &files);
        let record = sign(&mut store, &sealed, "a title");
        assert_eq!(record.title, "");
        let version = SealedVersion::open(&store, &record, &read_key(1)).expect("opened");
        assert_eq!(version.title(), "a title");
        assert_eq!(version.files().len(), files.len());
        assert_eq!(version.content(), &sealed);
        assert_eq!(version.verify(&store), Ok(()));
        for (path, bytes) in &files {
            assert_eq!(&read(&store, &version, path), bytes, "{path}");
            assert_eq!(
                version.find(path).expect("found").media_type(),
                "text/plain"
            );
        }

        // As plain files, for their owner only, and never into a directory that
        // is there.
        let scratch = Scratch::new("sealed-extract");
        let target = scratch.path().join("out");
        version.extract(&store, &target).expect("written");
        for (path, bytes) in &files {
            let path = target.join(path);
            assert_eq!(&fs::read(&path).expect("read"), bytes);
            let mode = |path: &Path| fs::metadata(path).expect("there").permissions().mode();
            assert_eq!(mode(&path) & 0o777, 0o600);
            assert_eq!(mode(path.parent().expect("a parent")) & 0o777, 0o700);
        }
        let again = version.extract(&store, &target);
        assert_eq!(code(again), NetworkCode::StateUnwritable);
        assert!(target.exists());
        // What is not complete leaves nothing behind.
        let chunk = version.files[1].chunks[0].0;
        store.delete(&chunk).expect("deleted");
        let other = scratch.path().join("other");
        let result = version.extract(&store, &other);
        assert_eq!(code(result), NetworkCode::BlobMissing);
        assert!(!other.exists());
    }

    #[test]
    fn a_site_without_files_and_one_with_a_long_manifest_read_back() {
        let mut store = MemoryStore::new();
        let empty = seal_files(&mut store, &generation(1), &[]);
        let record = sign(&mut store, &empty, "");
        let version = SealedVersion::open(&store, &record, &read_key(1)).expect("opened");
        assert!(version.files().is_empty());

        let part = "x".repeat(200);
        let paths: Vec<String> = (0..700)
            .map(|number| format!("{part}/{part}/{number:04}"))
            .collect();
        let files: Vec<(&str, Vec<u8>)> = paths
            .iter()
            .map(|path| (path.as_str(), path.as_bytes()[400..].to_vec()))
            .collect();
        let sealed = seal_files(&mut store, &generation(1), &files);
        assert!(sealed.manifest.chunks.len() > 1);
        let record = sign(&mut store, &sealed, "");
        let version = SealedVersion::open(&store, &record, &read_key(1)).expect("opened");
        for (path, bytes) in &files {
            assert_eq!(&read(&store, &version, path), bytes);
        }
    }

    #[test]
    fn a_change_of_one_byte_changes_exactly_its_chunk_and_the_manifest() {
        let mut store = MemoryStore::new();
        let large = content(3 * CHUNK_SIZE + 9);
        let mut changed = large.clone();
        changed[CHUNK_SIZE + 5] ^= 0x10;
        let versions = [large, changed].map(|bytes| {
            let files = [("a", bytes), ("b", content(5000)), ("c", content(5000))];
            let sealed = seal_files(&mut store, &generation(1), &files);
            let record = sign(&mut store, &sealed, "");
            let version = SealedVersion::open(&store, &record, &read_key(1)).expect("opened");
            (blobs(&store, &record), version)
        });
        let [(before, old), (after, new)] = versions;
        // Four chunks of the first file, one that two files share, and one of
        // the manifest.
        assert_eq!(before.len(), 6);
        let chunk = |version: &SealedVersion, at: usize| version.files[0].chunks[at].0;
        let manifest = |version: &SealedVersion| version.content.manifest.chunks[0].0;
        let gone: BTreeSet<ContentId> = before.difference(&after).copied().collect();
        let came: BTreeSet<ContentId> = after.difference(&before).copied().collect();
        assert_eq!(gone, BTreeSet::from([chunk(&old, 1), manifest(&old)]));
        assert_eq!(came, BTreeSet::from([chunk(&new, 1), manifest(&new)]));
    }

    #[test]
    fn a_reseal_changes_every_identifier() {
        let mut store = MemoryStore::new();
        let files = [("a", content(CHUNK_SIZE + 1)), ("b", content(10))];
        let first = seal_files(&mut store, &generation(1), &files);
        let first = sign(&mut store, &first, "");
        let second = seal_files(&mut store, &generation(2), &files);
        let second = sign(&mut store, &second, "");
        let walk = |record: &SiteRecord| {
            let walk = Walk::of_version(&store, record).expect("walked");
            assert_eq!(walk.first_missing(&store), None);
            walk.ids
        };
        assert!(walk(&first).is_disjoint(&walk(&second)));
    }

    #[test]
    fn a_wrong_key_is_refused_by_the_commitment_before_anything_is_decrypted() {
        let mut store = MemoryStore::new();
        let sealed = seal_files(&mut store, &generation(1), &[("a", content(10))]);
        let record = sign(&mut store, &sealed, "");
        // Nothing is in this store. With the right key that is what is wrong,
        // so with the wrong one nothing was even looked for.
        let empty = MemoryStore::new();
        let right = SealedVersion::open(&empty, &record, &read_key(1));
        assert_eq!(code(right), NetworkCode::BlobMissing);
        let wrong = SealedVersion::open(&empty, &record, &read_key(2));
        assert_eq!(code(wrong), NetworkCode::SealKeyWrong);
        let mut open = record.clone();
        open.sealed = None;
        let result = check_read_key(&open, &read_key(1));
        assert_eq!(code(result), NetworkCode::SealFormInvalid);
    }

    /// Opens a version whose publisher changed the manifest or the lists before
    /// they were sealed.
    fn lie(
        change: impl FnOnce(&mut Vec<SealedFile>, &mut BTreeMap<ContentId, u64>),
    ) -> Result<(), NetworkError> {
        let mut store = MemoryStore::new();
        let mut builder = SealedBuilder::new(&sealed_secret(1), &generation(1));
        for (path, len) in [("a", 5), ("b", CHUNK_SIZE + 1)] {
            builder
                .add_bytes(&mut store, path, &content(len))
                .expect("added");
        }
        change(&mut builder.files, &mut builder.blobs);
        let text = manifest_bytes(std::mem::take(&mut builder.files)).expect("written");
        let manifest = builder.add_text(&mut store, &text).expect("sealed");
        let sealed = SealedContent {
            generation: generation(1),
            manifest,
            lists: store_lists(&mut store, &builder.blobs).expect("listed"),
        };
        let record = sign(&mut store, &sealed, "");
        SealedVersion::open(&store, &record, &read_key(1))?.verify(&store)
    }

    #[test]
    fn a_publisher_that_lies_in_the_manifest_is_refused() {
        assert_eq!(lie(|_, _| {}), Ok(()));
        let form = NetworkCode::SealFormInvalid;
        // A chunk that is not in the lists.
        let result = lie(|files, blobs| {
            blobs.remove(&files[0].chunks[0].0);
        });
        assert_eq!(code(result), form);
        // One that is there with another length.
        let result = lie(|files, blobs| {
            blobs.insert(files[0].chunks[0].0, 4368);
        });
        assert_eq!(code(result), form);
        // A size that does not fit the number or the length of the chunks.
        for size in [0, 4097, CHUNK_SIZE as u64 + 1, u64::MAX] {
            assert_eq!(code(lie(|files, _| files[0].size = size)), form, "{size}");
        }
        // A path that leaves the site, or is no path.
        for path in ["../a", "/a", "", "a/../b", "a\\b", "a\nb"] {
            let result = lie(|files, _| files[0].path = path.to_owned());
            assert_eq!(code(result), form, "{path:?}");
        }
        // A path twice, and an order that is not sorted.
        let result = lie(|files, _| files.push(files[1].clone()));
        assert_eq!(code(result), form);
        assert_eq!(code(lie(|files, _| files.reverse())), form);
        let result = lie(|files, _| files[0].media_type = "text/html\r\nX: y".to_owned());
        assert_eq!(code(result), form);

        let closed = NetworkCode::SealNotOpened;
        // Padding that is not zero: the file is longer than the manifest says.
        assert_eq!(code(lie(|files, _| files[0].size = 4)), closed);
        // A key that does not open, and the chunk of another file.
        let result = lie(|files, _| files[0].chunks[0].1 = files[1].chunks[1].1.clone());
        assert_eq!(code(result), closed);
        let result = lie(|files, _| files[0].chunks[0].0 = files[1].chunks[1].0);
        assert_eq!(code(result), closed);
    }

    #[test]
    fn a_head_for_another_site_version_or_epoch_is_refused() {
        let mut store = MemoryStore::new();
        let sealed = seal_files(&mut store, &generation(1), &[("a", content(5))]);
        let site = site_secret(1).site_id();
        let key = read_key(1);
        let keys = EpochKeys::new(&key, &site, 1);
        let part = SealedPart {
            v: SEALED_VERSION,
            epoch: 1,
            commit: hex_encode(&keys.commitment()),
        };
        let right = HeadFile {
            v: SEALED_VERSION,
            kind: HEAD_KIND.to_owned(),
            site,
            seq: 1,
            epoch: 1,
            generation: generation(1),
            title: "a title".to_owned(),
            manifest: sealed.manifest.clone(),
        };
        let mut open = |change: &dyn Fn(&mut HeadFile)| -> Result<SealedVersion, NetworkError> {
            let mut head = right.clone();
            change(&mut head);
            // Encrypted for the version it is found in, so that it opens.
            let root = store_root(&mut store, &keys, 1, &head, &sealed.lists)?;
            let part = Some(part.clone());
            let (_, record) = sign_record(&sealed_secret(1), None, root, "", part, NOW)?;
            SealedVersion::open(&store, &record, &key)
        };
        assert!(open(&|_| {}).is_ok());
        let changes: [&dyn Fn(&mut HeadFile); 9] = [
            &|head| head.site = site_secret(2).site_id(),
            &|head| head.seq = 2,
            &|head| head.epoch = 2,
            &|head| head.v = 2,
            &|head| head.kind = MANIFEST_KIND.to_owned(),
            &|head| head.title = "x".repeat(81),
            &|head| head.title = "a\nb".to_owned(),
            &|head| head.manifest.size = 0,
            &|head| head.manifest.size += CHUNK_SIZE as u64,
        ];
        for (number, change) in changes.into_iter().enumerate() {
            let result = open(change);
            assert_eq!(code(result), NetworkCode::SealFormInvalid, "{number}");
        }
        // One byte of the manifest too few or too many.
        for by in [-1, 1] {
            let result = open(&|head| {
                head.manifest.size = head.manifest.size.saturating_add_signed(by);
            });
            assert!(result.is_err(), "{by}");
        }
    }

    #[test]
    fn what_a_host_alters_is_not_the_blob_that_was_asked_for() {
        let mut store = MemoryStore::new();
        let sealed = seal_files(&mut store, &generation(1), &[("a", content(5))]);
        let record = sign(&mut store, &sealed, "");
        let walk = Walk::of_version(&store, &record).expect("walked");
        for id in &walk.ids {
            let bytes = load(&store, id).expect("there");
            let mut altered = bytes.clone();
            altered[0] ^= 1;
            assert_ne!(ContentId::of(&altered), *id);
            assert_ne!(ContentId::of(&bytes[..bytes.len() - 1]), *id);
            assert_ne!(ContentId::of(&[bytes.as_slice(), &[0]].concat()), *id);
            // Damaged where it lies, it counts as absent.
            let mut damaged = store.clone();
            damaged.damage(id);
            let opened = SealedVersion::open(&damaged, &record, &read_key(1))
                .and_then(|version| version.verify(&damaged));
            assert_eq!(code(opened), NetworkCode::BlobMissing);
        }
    }

    fn entry(text: &str, len: u64) -> (ContentId, u64) {
        (ContentId::of(text.as_bytes()), len)
    }

    fn sorted(mut blobs: Vec<(ContentId, u64)>) -> SealedList {
        blobs.sort_unstable();
        SealedList { blobs }
    }

    /// The bytes of a list, whatever is in it.
    fn list_bytes(list: &SealedList) -> Vec<u8> {
        let file = ListFile {
            v: SEALED_VERSION,
            kind: LIST_KIND.to_owned(),
            blobs: list.blobs.clone(),
        };
        to_text(&file).expect("written")
    }

    #[test]
    fn a_list_that_is_not_sorted_or_names_a_blob_twice_is_refused() {
        let entries = vec![entry("a", 4112), entry("b", 262_160), entry("c", 4368)];
        let good = sorted(entries);
        let bytes = list_bytes(&good);
        assert_eq!(good.to_bytes(), Ok(bytes.clone()));
        assert_eq!(SealedList::from_bytes(&bytes), Ok(good.clone()));
        let mut reversed = good.clone();
        reversed.blobs.reverse();
        let mut twice = good.clone();
        twice.blobs.insert(1, twice.blobs[0]);
        let empty = SealedList { blobs: Vec::new() };
        for wrong in [reversed, twice, empty] {
            let result = SealedList::from_bytes(&list_bytes(&wrong));
            assert_eq!(code(result), NetworkCode::SealFormInvalid);
            assert!(wrong.to_bytes().is_err());
        }
        // From one list to the next.
        let first = sorted(good.blobs[..2].to_vec());
        let second = sorted(good.blobs[2..].to_vec());
        assert_eq!(second.check_after(&first), Ok(()));
        assert!(first.check_after(&second).is_err());
        assert!(first.check_after(&first).is_err());
        assert!(first.check_place(true).is_ok() && first.check_place(false).is_err());
    }

    #[test]
    fn sealed_sizes_that_no_padding_gives_are_refused() {
        for len in [0, 16, 4096, 4111, 4113, 4367, 16_384, 262_144, 262_161] {
            let list = sorted(vec![entry("a", 4112), entry("b", len)]);
            let result = SealedList::from_bytes(&list_bytes(&list));
            assert_eq!(code(result), NetworkCode::SealLengthInvalid, "{len}");
        }
    }

    #[test]
    fn a_long_list_is_split_and_put_together() {
        let mut store = MemoryStore::new();
        let count = MAX_LIST_ENTRIES + 3;
        let all: BTreeMap<ContentId, u64> = (0..count)
            .map(|number| entry(&number.to_string(), 4112))
            .collect();
        let lists = store_lists(&mut store, &all).expect("stored");
        assert_eq!(lists.len(), 2);
        let head = ContentId::of(b"head");
        let mut listing = |lists: Vec<ContentId>| -> Result<Listing, NetworkError> {
            let root = SealedRoot { head, lists };
            let root = store.put(&root.to_bytes()?)?;
            Listing::read(&store, &root)
        };
        let right = listing(lists.clone()).expect("listed");
        assert_eq!(right.blobs, all);
        assert_eq!((right.head, &right.lists), (head, &lists));
        let form = NetworkCode::SealFormInvalid;
        assert_eq!(code(listing(vec![lists[1], lists[0]])), form);
        assert_eq!(code(listing(vec![lists[0], lists[0]])), form);
        assert_eq!(code(listing(vec![])), form);
        assert_eq!(code(listing(vec![lists[1]; MAX_LISTS + 1])), form);
        let missing = listing(vec![ContentId::of(b"not there")]);
        assert_eq!(code(missing), NetworkCode::BlobMissing);
    }

    #[test]
    fn a_root_is_read_strictly() {
        let root = SealedRoot {
            head: ContentId::of(b"head"),
            lists: vec![ContentId::of(b"list")],
        };
        let text = String::from_utf8(root.to_bytes().expect("written")).expect("text");
        assert_eq!(SealedRoot::from_bytes(text.as_bytes()), Ok(root));
        for (from, to) in [
            (",\"wraps\":null", ""),
            ("null", "{}"),
            ("null", "\"b\""),
            ("\"v\":1", "\"v\":2"),
            ("sealed-root", "sealed-list"),
            ("{", "{\"more\":1,"),
            ("{", "{\"v\":1,"),
        ] {
            let wrong = text.replacen(from, to, 1);
            assert_ne!(wrong, text);
            let result = SealedRoot::from_bytes(wrong.as_bytes());
            assert_eq!(code(result), NetworkCode::SealFormInvalid, "{wrong}");
        }
    }

    /// What the fuzzing of the parsers begins with: no input stops the program.
    #[test]
    fn changed_texts_are_read_or_refused_and_nothing_else() {
        let mut store = MemoryStore::new();
        let files = [("a", content(5)), ("b/c", content(CHUNK_SIZE + 1))];
        let sealed = seal_files(&mut store, &generation(1), &files);
        let record = sign(&mut store, &sealed, "title");
        let root = load(&store, &record.root).expect("there");
        let list = load(&store, &sealed.lists[0]).expect("there");
        let version = SealedVersion::open(&store, &record, &read_key(1)).expect("opened");
        let manifest = manifest_bytes(version.files.clone()).expect("written");
        let listing = Listing::read(&store, &record.root).expect("listed");
        let keys = EpochKeys::new(&read_key(1), &record.site, 1);
        let head = load(&store, &listing.head).expect("there");
        let head = keys.open_head(1, &head).expect("opened");
        let mut padded = u32::try_from(head.len())
            .expect("short")
            .to_be_bytes()
            .to_vec();
        padded.extend_from_slice(&head);

        let parse = |kind: usize, bytes: &[u8]| match kind {
            0 => SealedRoot::from_bytes(bytes).is_ok(),
            1 => SealedList::from_bytes(bytes).is_ok(),
            2 => manifest_files(bytes).is_ok(),
            _ => crate::seal::head_text(bytes)
                .and_then(|text| from_text::<HeadFile>(text, "head"))
                .is_ok(),
        };
        let mut random: u64 = 1;
        let mut next = |below: usize| {
            random = random
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (random >> 33) as usize % below
        };
        let texts: [&[u8]; 4] = [&root, &list, &manifest, &padded];
        for (kind, text) in texts.into_iter().enumerate() {
            assert!(parse(kind, text), "{kind}");
            let mut refused = 0;
            for _ in 0..2000 {
                let mut changed = text.to_vec();
                match next(4) {
                    0 => changed.truncate(next(text.len())),
                    1 => changed[next(text.len())] = next(256) as u8,
                    2 => changed.insert(next(text.len()), b"0\"[]{},:-e"[next(10)]),
                    _ => {
                        let from = next(text.len());
                        let to = next(text.len());
                        changed.swap(from, to);
                    }
                }
                if !parse(kind, &changed) {
                    refused += 1;
                }
            }
            assert!(refused > 1000, "{kind}: {refused}");
        }
    }

    #[test]
    fn no_error_and_no_debug_form_tells_a_secret() {
        let path = "very-private-path";
        let result = lie(|files, _| files[0].path = format!("../{path}"));
        let error = result.expect_err("refused");
        assert!(!error.to_string().contains(path), "{error}");
        let mut store = MemoryStore::new();
        let sealed = seal_files(&mut store, &generation(1), &[(path, content(5))]);
        let record = sign(&mut store, &sealed, "very-private-title");
        let version = SealedVersion::open(&store, &record, &read_key(1)).expect("opened");
        let shown = format!("{version:?} {:?} {sealed:?}", version.files());
        assert!(!shown.contains("very-private"), "{shown}");
        let key = serde_json::to_string(&version.files[0].chunks[0].1).expect("written");
        assert!(!shown.contains(key.trim_matches('"')), "{shown}");
    }

    // ----- The independent reference ------------------------------------

    fn text<'a>(value: &'a Value, name: &str) -> &'a str {
        value[name].as_str().expect(name)
    }

    fn number(value: &Value, name: &str) -> u64 {
        value[name].as_u64().expect(name)
    }

    fn bytes<const N: usize>(value: &Value, name: &str) -> [u8; N] {
        hex_decode_array(text(value, name)).expect(name)
    }

    fn stored(store: &MemoryStore, id: &ContentId) -> String {
        let bytes = load(store, id).expect("there");
        String::from_utf8(bytes).expect("text")
    }

    /// Seals these files as the reference did, and compares every byte.
    fn check_version(vectors: &Value, name: &str, files: &[(String, Vec<u8>)]) {
        let expected = &vectors[name];
        let secret = SiteSecret::of_sealed_site(bytes(vectors, "site_seed"));
        let site = secret.site_id();
        assert_eq!(site.to_string(), text(vectors, "site"));
        let generation = Generation::from_bytes(bytes(expected, "gen"));
        let key = ReadKey::from_bytes(bytes(expected, "read_key"));
        let (epoch, seq) = (number(expected, "epoch"), number(expected, "seq"));

        let mut store = MemoryStore::new();
        let mut builder = SealedBuilder::new(&secret, &generation);
        for (path, bytes) in files {
            builder.add_bytes(&mut store, path, bytes).expect("added");
        }
        let mut sealed = builder.files.clone();
        sealed.sort_by(|one, other| one.path.cmp(&other.path));
        let chunks: Pieces = sealed.iter().flat_map(|file| file.chunks.clone()).collect();
        let json = |pieces: &Pieces| serde_json::to_value(pieces).expect("JSON");
        assert_eq!(json(&chunks), expected["file_chunks"], "{name}");
        let manifest = manifest_bytes(sealed).expect("written");
        let hash = hex_encode(&crate::content::sha_256(&[manifest.as_slice()]));
        assert_eq!(hash, text(expected, "manifest_sha256"), "{name}");

        let content = builder.finish(&mut store).expect("finished");
        assert_eq!(content.manifest.size, number(expected, "manifest_size"));
        let place = json(&content.manifest.chunks);
        assert_eq!(place, expected["manifest_chunks"], "{name}");
        let lists = serde_json::to_value(&content.lists).expect("JSON");
        assert_eq!(lists, expected["list_ids"], "{name}");
        let texts: Vec<String> = content.lists.iter().map(|id| stored(&store, id)).collect();
        let texts = serde_json::to_value(texts).expect("JSON");
        assert_eq!(texts, expected["lists"], "{name}");

        let keys = EpochKeys::new(&key, &site, epoch);
        let commitment = hex_encode(&keys.commitment());
        assert_eq!(commitment, text(expected, "commit"), "{name}");
        let head = HeadFile {
            v: SEALED_VERSION,
            kind: HEAD_KIND.to_owned(),
            site,
            seq,
            epoch,
            generation,
            title: text(expected, "title").to_owned(),
            manifest: content.manifest.clone(),
        };
        let written = String::from_utf8(to_text(&head).expect("written")).expect("text");
        assert_eq!(written, text(expected, "head_text"), "{name}");
        let root = store_root(&mut store, &keys, seq, &head, &content.lists).expect("stored");
        assert_eq!(root.to_string(), text(expected, "root_id"), "{name}");
        assert_eq!(stored(&store, &root), text(expected, "root"), "{name}");
        let listing = Listing::read(&store, &root).expect("listed");
        assert_eq!(listing.head.to_string(), text(expected, "head_id"));
        let head = load(&store, &listing.head).expect("there");
        assert_eq!(hex_encode(&head[..32]), text(expected, "head_salt"));
        assert_eq!(listing.check_lengths(&store), Ok(()));

        // What the reference made can be read as well as what is made here.
        let record = SiteRecord {
            site,
            seq,
            published_at: NOW,
            root,
            title: String::new(),
            previous: None,
            sealed: Some(SealedPart {
                v: SEALED_VERSION,
                epoch,
                commit: commitment,
            }),
        };
        let version = SealedVersion::open(&store, &record, &key).expect("opened");
        assert_eq!(version.title(), text(expected, "title"));
        for (path, bytes) in files {
            assert_eq!(&read(&store, &version, path), bytes);
        }
    }

    #[test]
    fn sealing_vectors_match_the_independent_reference() {
        let vectors = include_str!("../tests/vectors/sealing.json");
        let vectors: Value = serde_json::from_str(vectors).expect("JSON");
        let files: Vec<(String, Vec<u8>)> = vectors["files"]
            .as_array()
            .expect("files")
            .iter()
            .map(|file| {
                let path = text(file, "path");
                assert_eq!(media_type_for(path), text(file, "media_type"));
                let salt = number(file, "salt");
                let bytes = (0..number(file, "size"))
                    .map(|index| ((index * index + salt) % 251) as u8)
                    .collect();
                (path.to_owned(), bytes)
            })
            .collect();
        assert!(!files.is_empty());
        check_version(&vectors, "version", &files);
        check_version(&vectors, "again", &files);
        let hello = [("a.txt".to_owned(), b"hello".to_vec())];
        check_version(&vectors, "hello", &hello);
        let wide: Vec<(String, Vec<u8>)> = (0..600)
            .map(|number| {
                let first = format!("{number:04}{}", "x".repeat(246));
                (format!("{first}/{}", "y".repeat(200)), Vec::new())
            })
            .collect();
        check_version(&vectors, "wide", &wide);
        // One version number twice: neither the salt nor the head is the same.
        let (first, again) = (&vectors["version"], &vectors["again"]);
        for name in ["head_salt", "head_key", "head_id"] {
            assert_ne!(first[name], again[name]);
        }
        assert_eq!(first["file_chunks"], again["file_chunks"]);
    }
}
