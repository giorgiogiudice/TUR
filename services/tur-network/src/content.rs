// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Content by its hash: identifiers, chunks, and the lists that hold them
//! together.
//!
//! Everything that is stored or fetched is a **blob**: some bytes, named by
//! their [`ContentId`]. A blob is one of three things:
//!
//! * a chunk of a file, [`CHUNK_SIZE`] bytes long, or shorter if it is the
//!   last one;
//! * a [`FileManifest`]: the chunks of one file, in order;
//! * a [`TreeManifest`]: the files of one site, by their paths.
//!
//! So one identifier, that of the tree manifest, stands for a whole site, and
//! whoever knows it can verify every byte, whoever the bytes come from.
//!
//! # Why chunks have a fixed size
//!
//! It is simple, and two programs always cut a file at the same places. It is
//! also what encrypted content will need: chunks of one size say little about
//! what is in them.
//!
//! # Why JSON is no problem here
//!
//! A manifest is written once, by whoever publishes it, and its identifier is
//! made of the bytes that were written. Those bytes are what is stored and
//! what travels. Nobody writes a manifest anew to verify it, so it does not
//! matter that the same list could be written as JSON in other ways.

use std::fmt;
use std::str::FromStr;

use ring::digest;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::codes::{NetworkCode, NetworkError};
use crate::encoding::{base32_decode, base32_encode};
use crate::files::place;
use crate::wire::MAX_FRAME;

/// The size of every chunk but the last of a file, in bytes.
pub const CHUNK_SIZE: usize = 256 * 1024;

/// The most chunks a file may have. That makes 1 GiB.
pub const MAX_FILE_CHUNKS: usize = 4096;

/// The largest file, in bytes.
pub const MAX_FILE_SIZE: u64 = (MAX_FILE_CHUNKS as u64) * (CHUNK_SIZE as u64);

/// The largest file manifest, in bytes.
pub const MAX_FILE_MANIFEST: usize = 512 * 1024;

/// The most files a site may have.
pub const MAX_TREE_ENTRIES: usize = 4096;

/// The largest tree manifest, in bytes: it has to fit into one frame.
pub const MAX_TREE_MANIFEST: usize = MAX_FRAME;

/// The most content one site may have, in bytes. It bounds what fetching a
/// site can cost.
pub const MAX_SITE_SIZE: u64 = 16 * 1024 * 1024 * 1024;

/// The largest blob, in bytes: it has to fit into one frame.
pub const MAX_BLOB: usize = MAX_FRAME;

/// The longest path of a file in a site, in bytes.
pub const MAX_PATH: usize = 1024;

/// The longest part of a path, in bytes.
pub const MAX_PATH_SEGMENT: usize = 255;

/// The version of both manifests.
pub const MANIFEST_VERSION: u32 = 1;

/// The one hash algorithm of this version.
const SHA_256: u8 = 0x01;

/// The name of some bytes: a hash algorithm and the hash.
///
/// Its text form is the letter `b` and 53 characters of lowercase base32, and
/// there is exactly one for each identifier. The first byte names the
/// algorithm: `0x01` is SHA-256, and every other one is refused today.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ContentId([u8; 33]);

impl ContentId {
    /// The identifier of these bytes.
    pub fn of(bytes: &[u8]) -> ContentId {
        ContentId::from_digest(&sha_256(&[bytes]))
    }

    fn from_digest(hash: &[u8; 32]) -> ContentId {
        let mut id = [SHA_256; 33];
        id[1..].copy_from_slice(hash);
        ContentId(id)
    }

    /// The algorithm byte and the hash.
    pub const fn as_bytes(&self) -> &[u8; 33] {
        &self.0
    }
}

/// The SHA-256 hash of some pieces of data, one after the other.
pub(crate) fn sha_256(pieces: &[&[u8]]) -> [u8; 32] {
    let mut context = digest::Context::new(&digest::SHA256);
    for &piece in pieces {
        context.update(piece);
    }
    let mut hash = [0u8; 32];
    hash.copy_from_slice(context.finish().as_ref());
    hash
}

impl fmt::Display for ContentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "b{}", base32_encode(&self.0))
    }
}

impl fmt::Debug for ContentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentId({self})")
    }
}

impl FromStr for ContentId {
    type Err = NetworkError;

    fn from_str(text: &str) -> Result<ContentId, NetworkError> {
        let invalid = || {
            NetworkError::new(
                NetworkCode::ContentIdInvalid,
                "a content identifier is the letter b and 53 characters of a-z and 2-7",
            )
        };
        let bytes = text
            .strip_prefix('b')
            .and_then(base32_decode)
            .ok_or_else(invalid)?;
        let id = <[u8; 33]>::try_from(bytes).map_err(|_| invalid())?;
        if id[0] != SHA_256 {
            return Err(NetworkError::new(
                NetworkCode::ContentIdInvalid,
                format!("hash algorithm {} is not known", id[0]),
            ));
        }
        Ok(ContentId(id))
    }
}

impl Serialize for ContentId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for ContentId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<ContentId, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse::<ContentId>()
            .map_err(|_| serde::de::Error::custom("not a content identifier"))
    }
}

fn invalid(detail: impl Into<String>) -> NetworkError {
    NetworkError::new(NetworkCode::ManifestInvalid, detail)
}

/// The chunks of one file.
///
/// Its bytes are its JSON text with the properties in the order below, and
/// the identifier of the file is the [`ContentId`] of these bytes. An empty
/// file has no chunk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileManifest {
    /// The version, [`MANIFEST_VERSION`].
    pub v: u32,
    /// The size of the file, in bytes.
    pub size: u64,
    /// The size of every chunk but the last, [`CHUNK_SIZE`].
    pub chunk_size: u32,
    /// The chunks, in order.
    pub chunks: Vec<ContentId>,
}

impl FileManifest {
    /// The manifest of a file of this size with these chunks.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::FileTooLarge`], and [`NetworkCode::ManifestInvalid`] if
    /// the number of chunks does not go with the size.
    pub fn new(size: u64, chunks: Vec<ContentId>) -> Result<FileManifest, NetworkError> {
        if size > MAX_FILE_SIZE {
            return Err(NetworkError::new(
                NetworkCode::FileTooLarge,
                format!("the file has {size} bytes, the limit is {MAX_FILE_SIZE}"),
            ));
        }
        let manifest = FileManifest {
            v: MANIFEST_VERSION,
            size,
            chunk_size: CHUNK_SIZE as u32,
            chunks,
        };
        manifest.validate()?;
        Ok(manifest)
    }

    /// Checks every rule for a manifest that comes from somebody else.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::ManifestInvalid`].
    pub fn validate(&self) -> Result<(), NetworkError> {
        if self.v != MANIFEST_VERSION {
            return Err(invalid(format!("file version {} is not known", self.v)));
        }
        if u64::from(self.chunk_size) != CHUNK_SIZE as u64 {
            return Err(invalid(format!(
                "chunks of {} bytes are not known",
                self.chunk_size
            )));
        }
        if self.size > MAX_FILE_SIZE || self.chunks.len() > MAX_FILE_CHUNKS {
            return Err(invalid("the file is above the limit"));
        }
        if self.chunks.len() as u64 != self.size.div_ceil(CHUNK_SIZE as u64) {
            return Err(invalid(format!(
                "{} chunks do not make {} bytes",
                self.chunks.len(),
                self.size
            )));
        }
        Ok(())
    }

    /// How long the chunk at this position is. Zero if there is none.
    pub fn chunk_length(&self, position: usize) -> usize {
        let start = (position as u64).saturating_mul(CHUNK_SIZE as u64);
        let left = self.size.saturating_sub(start);
        // At most the size of a chunk, so it fits.
        left.min(CHUNK_SIZE as u64) as usize
    }

    /// The bytes to store.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::ManifestInvalid`], which no valid manifest causes.
    pub fn to_bytes(&self) -> Result<Vec<u8>, NetworkError> {
        manifest_bytes(self, MAX_FILE_MANIFEST)
    }

    /// Reads the bytes of a file manifest strictly.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::ManifestInvalid`].
    pub fn from_bytes(bytes: &[u8]) -> Result<FileManifest, NetworkError> {
        check_manifest_size(bytes.len(), MAX_FILE_MANIFEST)?;
        let manifest: FileManifest = serde_json::from_slice(bytes)
            .map_err(|error| invalid(format!("not a list of chunks{}", place(&error))))?;
        manifest.validate()?;
        Ok(manifest)
    }
}

fn manifest_bytes<T: Serialize>(manifest: &T, limit: usize) -> Result<Vec<u8>, NetworkError> {
    let bytes = serde_json::to_vec(manifest)
        .map_err(|error| invalid(format!("cannot be written as JSON{}", place(&error))))?;
    check_manifest_size(bytes.len(), limit)?;
    Ok(bytes)
}

fn check_manifest_size(size: usize, limit: usize) -> Result<(), NetworkError> {
    if size > limit {
        return Err(invalid(format!(
            "the list has {size} bytes, the limit is {limit}"
        )));
    }
    Ok(())
}

/// One file of a site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeEntry {
    /// The path below the root of the site ([`validate_path`]).
    pub path: String,
    /// The identifier of its [`FileManifest`].
    pub file: ContentId,
    /// Its size in bytes, the same as in the file manifest.
    pub size: u64,
    /// What it is, for example `text/html`.
    pub media_type: String,
}

/// The files of one site.
///
/// The entries are sorted by their paths, compared byte by byte, and no path
/// is there twice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeManifest {
    /// The version, [`MANIFEST_VERSION`].
    pub v: u32,
    /// The files.
    pub entries: Vec<TreeEntry>,
}

impl TreeManifest {
    /// The manifest with these files, in any order.
    ///
    /// # Errors
    ///
    /// Those of [`TreeManifest::validate`].
    pub fn new(mut entries: Vec<TreeEntry>) -> Result<TreeManifest, NetworkError> {
        entries.sort_by(|one, other| one.path.as_bytes().cmp(other.path.as_bytes()));
        let tree = TreeManifest {
            v: MANIFEST_VERSION,
            entries,
        };
        tree.validate()?;
        Ok(tree)
    }

    /// Checks every rule for a manifest that comes from somebody else.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SiteTooLarge`] above a limit,
    /// [`NetworkCode::SitePathInvalid`] for a path, and
    /// [`NetworkCode::ManifestInvalid`] for the rest.
    pub fn validate(&self) -> Result<(), NetworkError> {
        if self.v != MANIFEST_VERSION {
            return Err(invalid(format!("tree version {} is not known", self.v)));
        }
        if self.entries.len() > MAX_TREE_ENTRIES {
            return Err(too_large(format!(
                "{} files, the limit is {MAX_TREE_ENTRIES}",
                self.entries.len()
            )));
        }
        let mut total: u64 = 0;
        let mut before: Option<&str> = None;
        for entry in &self.entries {
            validate_path(&entry.path)?;
            if let Some(path) = before
                && path.as_bytes() >= entry.path.as_bytes()
            {
                return Err(invalid("the files are not sorted or one is there twice"));
            }
            before = Some(entry.path.as_str());
            if !is_media_type(&entry.media_type) {
                return Err(invalid("a media type is not usable"));
            }
            if entry.size > MAX_FILE_SIZE {
                return Err(invalid("a file is above the limit"));
            }
            total = total.saturating_add(entry.size);
        }
        if total > MAX_SITE_SIZE {
            return Err(too_large(format!(
                "{total} bytes, the limit is {MAX_SITE_SIZE}"
            )));
        }
        Ok(())
    }

    /// The file with exactly this path.
    pub fn find(&self, path: &str) -> Option<&TreeEntry> {
        self.entries.iter().find(|entry| entry.path == path)
    }

    /// The bytes to store.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SiteTooLarge`] above [`MAX_TREE_MANIFEST`].
    pub fn to_bytes(&self) -> Result<Vec<u8>, NetworkError> {
        let bytes = manifest_bytes(self, usize::MAX)?;
        if bytes.len() > MAX_TREE_MANIFEST {
            return Err(too_large(format!(
                "the list of files has {} bytes, the limit is {MAX_TREE_MANIFEST}",
                bytes.len()
            )));
        }
        Ok(bytes)
    }

    /// Reads the bytes of a tree manifest strictly.
    ///
    /// # Errors
    ///
    /// Those of [`TreeManifest::validate`].
    pub fn from_bytes(bytes: &[u8]) -> Result<TreeManifest, NetworkError> {
        check_manifest_size(bytes.len(), MAX_TREE_MANIFEST)?;
        let tree: TreeManifest = serde_json::from_slice(bytes)
            .map_err(|error| invalid(format!("not a list of files{}", place(&error))))?;
        tree.validate()?;
        Ok(tree)
    }
}

fn too_large(detail: String) -> NetworkError {
    NetworkError::new(NetworkCode::SiteTooLarge, detail)
}

/// Checks the path of a file in a site.
///
/// A path is relative and its parts are separated by `/`. No part is empty,
/// `.` or `..`, or longer than [`MAX_PATH_SEGMENT`] bytes; there is no
/// backslash and no control character; the whole has at most [`MAX_PATH`]
/// bytes.
///
/// # Errors
///
/// [`NetworkCode::SitePathInvalid`]. The detail shows the path with its
/// control characters escaped.
pub fn validate_path(path: &str) -> Result<(), NetworkError> {
    let refused = |reason: &str| {
        NetworkError::new(NetworkCode::SitePathInvalid, format!("{path:?}: {reason}"))
    };
    if path.is_empty() {
        return Err(refused("the path is empty"));
    }
    if path.len() > MAX_PATH {
        return Err(refused("the path is too long"));
    }
    if path.contains('\\') || path.chars().any(char::is_control) {
        return Err(refused("the path has a backslash or a control character"));
    }
    for part in path.split('/') {
        if part.is_empty() {
            return Err(refused("a part of the path is empty"));
        }
        if part == "." || part == ".." {
            return Err(refused("a part of the path is . or .."));
        }
        if part.len() > MAX_PATH_SEGMENT {
            return Err(refused("a part of the path is too long"));
        }
    }
    Ok(())
}

/// What is said of a file whose ending is not in the table.
const UNKNOWN_MEDIA_TYPE: &str = "application/octet-stream";

/// The media type of a file, by the ending of its name in any case.
pub fn media_type_for(path: &str) -> &'static str {
    let name = path.rsplit('/').next().unwrap_or(path);
    let Some((_, ending)) = name.rsplit_once('.') else {
        return UNKNOWN_MEDIA_TYPE;
    };
    match ending.to_ascii_lowercase().as_str() {
        "html" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        "pdf" => "application/pdf",
        "xml" => "application/xml",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        _ => UNKNOWN_MEDIA_TYPE,
    }
}

/// Whether a text has the form `type/subtype`, without parameters. A media
/// type ends up in a header one day, so nothing else may be in it.
pub(crate) fn is_media_type(text: &str) -> bool {
    let part = |part: &str| {
        !part.is_empty()
            && part.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"+-.".contains(&byte)
            })
    };
    text.len() <= 127
        && text
            .split_once('/')
            .is_some_and(|(kind, subtype)| part(kind) && part(subtype))
}

/// Puts a file together from its chunks, which may come from anywhere and in
/// any order.
#[derive(Debug, Clone)]
pub struct Assembler {
    manifest: FileManifest,
    chunks: Vec<Option<Vec<u8>>>,
}

impl Assembler {
    /// An assembler without any chunk.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::ManifestInvalid`].
    pub fn new(manifest: FileManifest) -> Result<Assembler, NetworkError> {
        manifest.validate()?;
        let chunks: Vec<Option<Vec<u8>>> = manifest.chunks.iter().map(|_| None).collect();
        Ok(Assembler { manifest, chunks })
    }

    /// Takes the chunk for a position. One that is there already is kept, and
    /// the same chunk again does no harm.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::ChunkMismatch`] if these are not the bytes the manifest
    /// names for the position, or their length is not right there.
    pub fn accept(&mut self, position: usize, bytes: Vec<u8>) -> Result<(), NetworkError> {
        let mismatch = |detail: String| NetworkError::new(NetworkCode::ChunkMismatch, detail);
        let Some(expected) = self.manifest.chunks.get(position) else {
            return Err(mismatch(format!("the file has no chunk {position}")));
        };
        let length = self.manifest.chunk_length(position);
        if bytes.len() != length {
            return Err(mismatch(format!(
                "chunk {position} has {} bytes instead of {length}",
                bytes.len()
            )));
        }
        if ContentId::of(&bytes) != *expected {
            return Err(mismatch(format!("chunk {position} has another hash")));
        }
        if let Some(slot) = self.chunks.get_mut(position) {
            *slot = Some(bytes);
        }
        Ok(())
    }

    /// The positions whose chunks have not arrived.
    pub fn missing(&self) -> Vec<usize> {
        self.chunks
            .iter()
            .enumerate()
            .filter(|(_, chunk)| chunk.is_none())
            .map(|(position, _)| position)
            .collect()
    }

    /// The file.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::FileIncomplete`] if a chunk is missing.
    pub fn finish(self) -> Result<Vec<u8>, NetworkError> {
        let mut file: Vec<u8> = Vec::new();
        for (position, chunk) in self.chunks.into_iter().enumerate() {
            match chunk {
                Some(bytes) => file.extend_from_slice(&bytes),
                None => {
                    return Err(NetworkError::new(
                        NetworkCode::FileIncomplete,
                        format!("chunk {position} is missing"),
                    ));
                }
            }
        }
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::hex_encode;

    fn code<T: fmt::Debug>(result: Result<T, NetworkError>) -> NetworkCode {
        result.expect_err("refused").code
    }

    /// A file of this many bytes that do not repeat from chunk to chunk.
    fn file(size: usize) -> Vec<u8> {
        (0..size)
            .map(|index| ((index / CHUNK_SIZE) as u8) ^ ((index % 251) as u8))
            .collect()
    }

    fn cut(bytes: &[u8]) -> (FileManifest, Vec<Vec<u8>>) {
        let chunks: Vec<Vec<u8>> = bytes.chunks(CHUNK_SIZE).map(<[u8]>::to_vec).collect();
        let ids: Vec<ContentId> = chunks.iter().map(|chunk| ContentId::of(chunk)).collect();
        let manifest = FileManifest::new(bytes.len() as u64, ids).expect("a manifest");
        (manifest, chunks)
    }

    #[test]
    fn an_identifier_has_one_text() {
        // The SHA-256 test vector for "abc" of FIPS 180-2.
        let id = ContentId::of(b"abc");
        assert_eq!(
            hex_encode(id.as_bytes()),
            "01ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let text = id.to_string();
        assert_eq!(text.len(), 54);
        assert!(text.starts_with('b'));
        assert_eq!(text.parse::<ContentId>(), Ok(id));
        let json = serde_json::to_string(&id).expect("written");
        assert_eq!(json, format!("\"{text}\""));
        assert_eq!(serde_json::from_str::<ContentId>(&json).expect("read"), id);

        let mut other = [0u8; 33];
        other[0] = 0x02;
        for wrong in [
            String::new(),
            "b".to_owned(),
            text[1..].to_owned(),
            text.to_uppercase(),
            format!("{text}a"),
            text[..53].to_owned(),
            text.replacen('b', "s", 1),
            // Another algorithm.
            format!("b{}", base32_encode(&other)),
        ] {
            let result = wrong.parse::<ContentId>();
            assert_eq!(code(result), NetworkCode::ContentIdInvalid, "{wrong}");
        }
    }

    #[test]
    fn files_of_every_shape_come_back() {
        for (size, count) in [
            (0, 0),
            (1, 1),
            (CHUNK_SIZE - 1, 1),
            (CHUNK_SIZE, 1),
            (CHUNK_SIZE + 1, 2),
            (2 * CHUNK_SIZE, 2),
            (2 * CHUNK_SIZE + 1, 3),
        ] {
            let bytes = file(size);
            let (manifest, chunks) = cut(&bytes);
            assert_eq!(chunks.len(), count, "{size}");
            let stored = manifest.to_bytes().expect("written");
            assert_eq!(FileManifest::from_bytes(&stored), Ok(manifest.clone()));
            let mut assembler = Assembler::new(manifest).expect("an assembler");
            assert_eq!(assembler.missing().len(), count);
            // The last one first.
            for (position, chunk) in chunks.into_iter().enumerate().rev() {
                assembler.accept(position, chunk).expect("accepted");
            }
            assert!(assembler.missing().is_empty());
            assert_eq!(assembler.finish(), Ok(bytes));
        }
    }

    #[test]
    fn only_the_right_chunk_is_taken() {
        let bytes = file(2 * CHUNK_SIZE + 5);
        let (manifest, chunks) = cut(&bytes);
        let mut assembler = Assembler::new(manifest).expect("an assembler");
        let mut wrong = chunks[0].clone();
        wrong[7] ^= 1;
        let mut long = chunks[2].clone();
        long.push(0);
        for (position, chunk) in [
            (0, wrong),
            (0, chunks[1].clone()),
            (0, chunks[2].clone()),
            (0, Vec::new()),
            (2, long),
            (2, chunks[2][..4].to_vec()),
            (3, chunks[2].clone()),
        ] {
            let result = assembler.accept(position, chunk);
            assert_eq!(code(result), NetworkCode::ChunkMismatch, "{position}");
        }
        assert_eq!(assembler.missing(), vec![0, 1, 2]);

        assembler.accept(1, chunks[1].clone()).expect("accepted");
        assembler.accept(1, chunks[1].clone()).expect("again");
        assert_eq!(assembler.missing(), vec![0, 2]);
        assert_eq!(
            code(assembler.clone().finish()),
            NetworkCode::FileIncomplete
        );
        assembler.accept(2, chunks[2].clone()).expect("accepted");
        assembler.accept(0, chunks[0].clone()).expect("accepted");
        assert_eq!(assembler.finish(), Ok(bytes));
    }

    #[test]
    fn a_file_manifest_has_to_add_up() {
        let (good, _) = cut(&file(CHUNK_SIZE + 1));
        let id = ContentId::of(b"x");
        let mut cases: Vec<FileManifest> = Vec::new();
        for change in 0..5 {
            let mut manifest = good.clone();
            match change {
                0 => manifest.v = 2,
                1 => manifest.chunk_size = 1024,
                2 => manifest.size = 2 * CHUNK_SIZE as u64 + 1,
                3 => manifest.size = CHUNK_SIZE as u64,
                _ => manifest.chunks.push(id),
            }
            cases.push(manifest);
        }
        let mut huge = good;
        huge.size = MAX_FILE_SIZE + 1;
        huge.chunks = vec![id; MAX_FILE_CHUNKS + 1];
        cases.push(huge);
        for manifest in cases {
            let bytes = serde_json::to_vec(&manifest).expect("written");
            let result = FileManifest::from_bytes(&bytes);
            assert_eq!(code(result), NetworkCode::ManifestInvalid);
        }
        assert_eq!(
            code(FileManifest::from_bytes(b"{}")),
            NetworkCode::ManifestInvalid
        );
        let large = FileManifest::new(MAX_FILE_SIZE + 1, Vec::new());
        assert_eq!(code(large), NetworkCode::FileTooLarge);
        // The largest one is within the limit of its bytes.
        let largest = FileManifest::new(MAX_FILE_SIZE, vec![id; MAX_FILE_CHUNKS]);
        assert!(largest.expect("allowed").to_bytes().is_ok());
    }

    fn entry(path: &str) -> TreeEntry {
        TreeEntry {
            path: path.to_owned(),
            file: ContentId::of(path.as_bytes()),
            size: 1,
            media_type: media_type_for(path).to_owned(),
        }
    }

    #[test]
    fn a_tree_is_sorted_and_strict() {
        let tree = TreeManifest::new(vec![entry("b"), entry("a/b"), entry("a.txt")]);
        let tree = tree.expect("a tree");
        let paths: Vec<&str> = tree
            .entries
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        assert_eq!(paths, ["a.txt", "a/b", "b"]);
        let bytes = tree.to_bytes().expect("written");
        assert_eq!(TreeManifest::from_bytes(&bytes), Ok(tree.clone()));
        assert!(tree.find("a/b").is_some());
        assert!(tree.find("a").is_none());

        let twice = TreeManifest::new(vec![entry("a"), entry("a")]);
        assert_eq!(code(twice), NetworkCode::ManifestInvalid);
        let mut unsorted = tree.clone();
        unsorted.entries.reverse();
        assert_eq!(code(unsorted.validate()), NetworkCode::ManifestInvalid);
        let mut version = tree.clone();
        version.v = 2;
        assert_eq!(code(version.validate()), NetworkCode::ManifestInvalid);
        let mut media = tree.clone();
        media.entries[0].media_type = "text/html\r\nx: y".to_owned();
        assert_eq!(code(media.validate()), NetworkCode::ManifestInvalid);
        let mut path = tree;
        path.entries[0].path = "../a".to_owned();
        assert_eq!(code(path.validate()), NetworkCode::SitePathInvalid);
    }

    #[test]
    fn a_tree_has_limits() {
        let many: Vec<TreeEntry> = (0..=MAX_TREE_ENTRIES)
            .map(|number| entry(&number.to_string()))
            .collect();
        assert_eq!(code(TreeManifest::new(many)), NetworkCode::SiteTooLarge);
        // Few enough files, but the list of them is too long.
        let long: Vec<TreeEntry> = (0..2000)
            .map(|number| {
                let part = "x".repeat(200);
                entry(&format!("{part}/{part}/{part}/{number}"))
            })
            .collect();
        let tree = TreeManifest::new(long).expect("a tree");
        assert_eq!(code(tree.to_bytes()), NetworkCode::SiteTooLarge);
        let heavy: Vec<TreeEntry> = (0..17)
            .map(|number| {
                let mut entry = entry(&number.to_string());
                entry.size = MAX_FILE_SIZE;
                entry
            })
            .collect();
        assert_eq!(code(TreeManifest::new(heavy)), NetworkCode::SiteTooLarge);
    }

    #[test]
    fn paths_mean_the_same_everywhere() {
        let longest = format!("{}/{}", "a".repeat(255), "b".repeat(255));
        for good in [
            "index.html",
            "a/b/c.txt",
            ".well-known/x",
            "..a",
            "a b/é.txt",
            longest.as_str(),
        ] {
            assert_eq!(validate_path(good), Ok(()), "{good}");
        }
        let segment = "a".repeat(256);
        let whole = vec!["a".repeat(204); 6].join("/");
        for wrong in [
            "",
            "/a",
            "a/",
            "a//b",
            ".",
            "..",
            "a/./b",
            "a/../b",
            "a\\b",
            "a\nb",
            "a\0",
            segment.as_str(),
            whole.as_str(),
        ] {
            assert_eq!(
                code(validate_path(wrong)),
                NetworkCode::SitePathInvalid,
                "{wrong:?}"
            );
        }
    }

    #[test]
    fn media_types_follow_the_ending() {
        for (path, expected) in [
            ("index.html", "text/html"),
            ("a/STYLE.CSS", "text/css"),
            ("x.mjs", "text/javascript"),
            ("photo.jpeg", "image/jpeg"),
            ("font.woff2", "font/woff2"),
            ("archive.tar.gz", UNKNOWN_MEDIA_TYPE),
            ("html", UNKNOWN_MEDIA_TYPE),
            ("a.html/file", UNKNOWN_MEDIA_TYPE),
        ] {
            assert_eq!(media_type_for(path), expected, "{path}");
            assert!(is_media_type(expected));
        }
        for wrong in ["", "text", "/html", "text/", "text/html; a=b", "Text/html"] {
            assert!(!is_media_type(wrong), "{wrong}");
        }
    }
}
