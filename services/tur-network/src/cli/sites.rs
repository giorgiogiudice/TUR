// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The commands for sites and for the store of blobs.
//!
//! They work on the state directory only. Publishing here puts a site into the
//! store and signs it; a running node, which does not exist yet, would then
//! make it available to others.
//!
//! A sealed site can be shown, printed, exported and imported here. It is
//! published by the daemon only, because its keys have to be on the disk before
//! anything is signed.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::Subcommand;
use serde::Serialize;
use zeroize::Zeroize;

use super::{Failure, emit, emit_json, now, random};
use crate::SCHEMA_VERSION;
use crate::blobstore::{BlobStore, DirStore, Pin, PinReason, Pins, Walk, collect_garbage};
use crate::codes::{NetworkCode, NetworkError};
use crate::content::{ContentId, FileManifest, MAX_TREE_ENTRIES, TreeManifest, validate_path};
use crate::files::{read_optional, write_atomic};
use crate::node::StateFile;
use crate::package;
use crate::seal::ReadKey;
use crate::sealed::SealedVersion;
use crate::sealkeys::{SealedKeys, SealedSites};
use crate::settings::Settings;
use crate::site::{
    SiteBook, SiteId, SiteRecord, SiteSecret, TreeBuilder, load_site_key, sealed_mark_path,
    sign_version, site_key_path, write_new_site_key,
};

/// The commands under `site`.
#[derive(Debug, Subcommand)]
pub enum SiteCommand {
    /// Create the key pair of a new site and print its identifier
    Create {
        /// Title for people, at most 80 characters
        #[arg(long, value_name = "TITLE", default_value = "")]
        title: String,
    },
    /// Publish a directory as the next version of a site. Every file in it is
    /// published, hidden ones too; symbolic links are refused
    Publish {
        /// Identifier or local name of the site
        site: String,
        /// The directory with the files
        directory: PathBuf,
        /// New title; without it the site keeps the one it has
        #[arg(long, value_name = "TITLE")]
        title: Option<String>,
    },
    /// List the sites this computer knows
    List,
    /// Show a site, its files and how much of its history is here
    Show {
        /// Identifier or local name of the site
        site: String,
    },
    /// Give a site a name that is used on this computer only
    Name {
        /// The name: a-z, 0-9 and -
        name: String,
        /// Identifier or another local name of the site
        site: String,
    },
    /// Write a site to a new directory, to carry it on any medium. The key of
    /// the site is not included
    Export {
        /// Identifier or local name of the site
        site: String,
        /// A directory that is empty or does not exist
        directory: PathBuf,
    },
    /// Verify a site that was exported and take it over
    Import {
        /// The directory
        directory: PathBuf,
        /// Of a sealed site, take the version in the package even if it cannot
        /// be read here and the one that is here can. That one is then given up
        #[arg(long)]
        replace_readable: bool,
    },
    /// Give up the copy of a site that was fetched or imported, and delete what
    /// nothing else needs. Nobody else can do this, not even its publisher
    Unpin {
        /// Identifier or local name of the site
        site: String,
    },
    /// Print one file of a site. With --json, print what is known of the file
    Cat {
        /// Identifier or local name of the site
        site: String,
        /// The path of the file, as shown by site show
        path: String,
    },
    /// Move the secret key of a site to another computer
    Key {
        /// What to do.
        #[command(subcommand)]
        command: SiteKeyCommand,
    },
}

impl SiteCommand {
    /// Whether the command changes the state directory.
    pub(super) fn writes_state(&self) -> bool {
        match self {
            SiteCommand::Create { .. }
            | SiteCommand::Publish { .. }
            | SiteCommand::Name { .. }
            | SiteCommand::Import { .. }
            | SiteCommand::Unpin { .. } => true,
            SiteCommand::List
            | SiteCommand::Show { .. }
            | SiteCommand::Export { .. }
            | SiteCommand::Cat { .. } => false,
            SiteCommand::Key { command } => matches!(command, SiteKeyCommand::Import { .. }),
        }
    }
}

/// The commands under `site key`.
#[derive(Debug, Subcommand)]
pub enum SiteKeyCommand {
    /// Copy the secret key to a new file. Whoever has the file can publish in
    /// the name of the site, for ever
    Export {
        /// Identifier or local name of the site
        site: String,
        /// The new file
        file: PathBuf,
    },
    /// Take the secret key of a site from a file
    Import {
        /// The file
        file: PathBuf,
    },
}

/// The commands under `store`.
#[derive(Debug, Subcommand)]
pub enum StoreCommand {
    /// Show how much is stored and why
    Status,
    /// Delete what no site needs any more, on this computer only
    Gc,
}

#[derive(Serialize)]
struct CreatedReport {
    schema_version: u32,
    kind: &'static str,
    site: SiteId,
    /// Only where a key was moved, and only if it is that of a sealed site.
    #[serde(skip_serializing_if = "Option::is_none")]
    sealed: Option<bool>,
}

#[derive(Serialize)]
struct VersionReport<'a> {
    schema_version: u32,
    kind: &'static str,
    site: SiteId,
    seq: u64,
    root: ContentId,
    title: &'a str,
}

#[derive(Serialize)]
struct ListedSite {
    site: SiteId,
    names: Vec<String>,
    title: String,
    seq: Option<u64>,
    root: Option<ContentId>,
    own: bool,
    withdrawn: bool,
    /// A withdrawn version is still on this computer, because the person
    /// fetched, imported or published it here.
    kept_withdrawn: bool,
}

#[derive(Serialize)]
struct ListReport {
    schema_version: u32,
    kind: &'static str,
    sites: Vec<ListedSite>,
}

#[derive(Serialize)]
struct ListedFile {
    path: String,
    size: u64,
    media_type: String,
}

#[derive(Serialize)]
struct ShowReport {
    schema_version: u32,
    kind: &'static str,
    site: SiteId,
    names: Vec<String>,
    seq: u64,
    root: ContentId,
    title: String,
    /// There for a sealed site only.
    #[serde(skip_serializing_if = "Option::is_none")]
    sealed: Option<SealedReport>,
    published_at: u64,
    withdrawn: bool,
    complete: bool,
    history: usize,
    files: Vec<ListedFile>,
}

#[derive(Serialize)]
struct SealedReport {
    epoch: u64,
    /// Whether the key is here. Without it there is no title and no file.
    readable: bool,
}

#[derive(Serialize)]
struct NameReport<'a> {
    schema_version: u32,
    kind: &'static str,
    name: &'a str,
    site: SiteId,
}

#[derive(Serialize)]
struct FileReport<'a> {
    schema_version: u32,
    kind: &'static str,
    site: SiteId,
    path: &'a str,
    size: u64,
    media_type: &'a str,
    /// The file manifest. A sealed site has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<ContentId>,
}

#[derive(Serialize)]
struct ListedPin {
    #[serde(flatten)]
    pin: Pin,
    /// It is kept and not given to anybody.
    withdrawn: bool,
}

#[derive(Serialize)]
struct StoreReport {
    schema_version: u32,
    kind: &'static str,
    bytes: u64,
    blobs: usize,
    pins: Vec<ListedPin>,
    hosted_bytes: u64,
    hosting_enabled: bool,
    hosting_quota_bytes: u64,
    hosting_quota_per_peer_bytes: u64,
}

#[derive(Serialize)]
struct GarbageReport {
    schema_version: u32,
    kind: &'static str,
    freed_bytes: u64,
}

#[derive(Serialize)]
struct UnpinnedReport {
    schema_version: u32,
    kind: &'static str,
    site: SiteId,
    freed_bytes: u64,
}

/// The part of the state directory that is about sites.
struct Local<'a> {
    directory: &'a Path,
    book: SiteBook,
    pins: Pins,
    store: DirStore,
}

impl Local<'_> {
    fn load(directory: &Path) -> Result<Local<'_>, NetworkError> {
        let book = match read_optional(&directory.join(StateFile::Sites.as_str()))? {
            Some(text) => SiteBook::from_json(&text)?,
            None => SiteBook::default(),
        };
        let pins = match read_optional(&directory.join(StateFile::Pins.as_str()))? {
            Some(text) => Pins::from_json(&text)?,
            None => Pins::default(),
        };
        Ok(Local {
            directory,
            book,
            pins,
            store: DirStore::new(directory),
        })
    }

    fn is_withdrawn(&self, pin: &Pin) -> bool {
        self.book.is_withdrawn(&pin.reason.site(), &pin.root)
    }

    fn save_book(&self) -> Result<(), NetworkError> {
        let path = self.directory.join(StateFile::Sites.as_str());
        write_atomic(&path, &self.book.to_json()?)
    }

    fn save_pins(&self) -> Result<(), NetworkError> {
        let path = self.directory.join(StateFile::Pins.as_str());
        write_atomic(&path, &self.pins.to_json()?)
    }

    /// The newest record of a site that is named on the command line.
    fn record(&self, site: &str) -> Result<SiteRecord, NetworkError> {
        let site = self.book.resolve(site)?;
        match self.book.newest(&site) {
            Some((record, _)) => Ok(record.clone()),
            None => Err(NetworkError::new(
                NetworkCode::SiteUnknown,
                format!("no version of {site} is here"),
            )),
        }
    }

    fn tree(&self, record: &SiteRecord) -> Result<TreeManifest, NetworkError> {
        TreeManifest::from_bytes(&self.blob(&record.root)?)
    }

    fn blob(&self, id: &ContentId) -> Result<Vec<u8>, NetworkError> {
        self.store.get(id)?.ok_or_else(|| {
            NetworkError::new(
                NetworkCode::BlobMissing,
                format!("the blob {id} is missing or damaged"),
            )
        })
    }

    /// The read key for a version of a sealed site, if it is here.
    fn read_key(&self, record: &SiteRecord) -> Result<Option<ReadKey>, NetworkError> {
        let path = self.directory.join(StateFile::SealedKeys.as_str());
        Ok(SealedKeys::load(&path)?.for_record(record).cloned())
    }

    /// Refuses to publish a sealed site as an open one, before anything of it
    /// is stored. `by_key` is whether the secret key of the site says that it is
    /// sealed.
    fn check_open(&self, site: &SiteId, by_key: bool) -> Result<(), NetworkError> {
        let path = self.directory.join(StateFile::SealedSites.as_str());
        let sealed = match read_optional(&path)? {
            Some(text) => SealedSites::from_json(&text)?.get(site).is_some(),
            None => false,
        };
        // What the daemon wrote beside the key of the site says the same, and
        // is still there when that list is lost. If it cannot be looked for,
        // it counts as being there.
        let mark = sealed_mark_path(self.directory, site);
        let marked = !matches!(mark.try_exists(), Ok(false));
        let newest = self.book.newest(site);
        let recorded = newest.is_some_and(|(record, _)| record.sealed.is_some());
        if by_key || sealed || marked || recorded {
            return Err(NetworkError::new(
                NetworkCode::SealHistoryInvalid,
                format!("{site} is sealed, and only the daemon publishes sealed sites"),
            ));
        }
        Ok(())
    }

    fn names(&self, site: &SiteId) -> Vec<String> {
        self.book
            .names_of(site)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }
}

pub(super) fn site(
    directory: &Path,
    command: &SiteCommand,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    match command {
        SiteCommand::Create { title } => create(directory, title, json, out),
        SiteCommand::Publish {
            site,
            directory: source,
            title,
        } => publish(directory, site, source, title.as_deref(), json, out),
        SiteCommand::List => list(directory, json, out),
        SiteCommand::Show { site } => show(directory, site, json, out),
        SiteCommand::Name { name, site } => set_name(directory, name, site, json, out),
        SiteCommand::Export {
            site,
            directory: target,
        } => export(directory, site, target, json, out),
        SiteCommand::Import {
            directory: source,
            replace_readable,
        } => import(directory, source, *replace_readable, json, out),
        SiteCommand::Unpin { site } => unpin(directory, site, json, out),
        SiteCommand::Cat { site, path } => cat(directory, site, path, json, out),
        SiteCommand::Key { command } => match command {
            SiteKeyCommand::Export { site, file } => key_export(directory, site, file, json, out),
            SiteKeyCommand::Import { file } => key_import(directory, file, json, out),
        },
    }
}

pub(super) fn store(
    directory: &Path,
    command: &StoreCommand,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    match command {
        StoreCommand::Status => store_status(directory, json, out),
        StoreCommand::Gc => store_gc(directory, json, out),
    }
}

fn print_site(
    kind: &'static str,
    site: SiteId,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    if json {
        return emit_json(
            out,
            &CreatedReport {
                schema_version: SCHEMA_VERSION,
                kind,
                site,
                sealed: None,
            },
        );
    }
    emit(out, &format!("{site}\n"))
}

/// As [`print_site`], after the key of a site was moved. If the site is sealed,
/// that is said.
fn print_key(
    kind: &'static str,
    secret: &SiteSecret,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let site = secret.site_id();
    if !secret.is_sealed() {
        return print_site(kind, site, json, out);
    }
    if json {
        return emit_json(
            out,
            &CreatedReport {
                schema_version: SCHEMA_VERSION,
                kind,
                site,
                sealed: Some(true),
            },
        );
    }
    emit(
        out,
        &format!(
            "{site}\nThis is the key of a sealed site. It says so wherever it is taken, and only \
             the daemon publishes with it. It opens nothing: who is to read the site needs a \
             read key.\n"
        ),
    )
}

fn print_version(
    kind: &'static str,
    record: &SiteRecord,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    if json {
        return emit_json(
            out,
            &VersionReport {
                schema_version: SCHEMA_VERSION,
                kind,
                site: record.site,
                seq: record.seq,
                root: record.root,
                title: &record.title,
            },
        );
    }
    emit(
        out,
        &format!(
            "Site:    {}\nVersion: {}\nRoot:    {}\n",
            record.site, record.seq, record.root
        ),
    )
}

fn create(directory: &Path, title: &str, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let mut local = Local::load(directory)?;
    let mut seed: [u8; 32] = random()?;
    let secret = SiteSecret::from_seed(seed);
    seed.zeroize();
    let site = secret.site_id();
    write_new_site_key(&site_key_path(directory, &site), &secret)?;
    local.book.created(site, title);
    local.save_book()?;
    print_site("site-created", site, json, out)
}

/// The key of a site, from its file in the state directory.
fn site_key(directory: &Path, site: &SiteId) -> Result<SiteSecret, NetworkError> {
    let path = site_key_path(directory, site);
    let secret = load_site_key(&path)?;
    if secret.site_id() != *site {
        return Err(NetworkError::new(
            NetworkCode::SiteKeyFormat,
            format!("{} holds the key of another site", path.display()),
        ));
    }
    Ok(secret)
}

fn publish(
    directory: &Path,
    site: &str,
    source: &Path,
    title: Option<&str>,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let now = now()?;
    let mut local = Local::load(directory)?;
    let site = local.book.resolve(site)?;
    let secret = site_key(directory, &site);
    let by_key = secret.as_ref().is_ok_and(SiteSecret::is_sealed);
    local.check_open(&site, by_key)?;
    let secret = secret?;
    let files = files_below(source, directory)?;
    let mut builder = TreeBuilder::default();
    for (path, file) in &files {
        let mut opened = File::open(file).map_err(|error| unreadable(file, &error))?;
        builder.add_file(&mut local.store, path, &mut opened)?;
    }
    let root = builder.finish(&mut local.store)?;

    let previous = local.book.newest(&site);
    let present = previous
        .map(|(record, _)| record.title.as_str())
        .or_else(|| local.book.created_title(&site))
        .unwrap_or_default();
    let title = title.unwrap_or(present);
    let previous = previous.map(|(_, envelope)| envelope);
    let (envelope, record) = sign_version(&secret, previous, root, title, now)?;
    local.book.insert(&envelope, now)?;
    local.pins.replace(Pin {
        root,
        reason: PinReason::Published { site },
        since: now,
        sealed: false,
    });
    local.save_book()?;
    local.save_pins()?;
    print_version("site-published", &record, json, out)
}

fn unreadable(path: &Path, error: &std::io::Error) -> NetworkError {
    NetworkError::new(
        NetworkCode::SiteSourceUnreadable,
        format!("cannot read {}: {error}", path.display()),
    )
}

fn path_refused(path: &Path, reason: &str) -> NetworkError {
    NetworkError::new(
        NetworkCode::SitePathInvalid,
        format!("{}: {reason}", path.display()),
    )
}

/// Every file below a directory, with its path in the site.
fn files_below(source: &Path, state: &Path) -> Result<Vec<(String, PathBuf)>, NetworkError> {
    let root = fs::canonicalize(source).map_err(|error| unreadable(source, &error))?;
    // The state directory has secret keys in it, and must never be published
    // by naming it, a directory in it or one above it.
    let has_keys = fs::canonicalize(state)
        .is_ok_and(|state| state.starts_with(&root) || root.starts_with(&state));
    if has_keys {
        return Err(path_refused(
            source,
            "this is, holds or is in the state directory with the secret keys",
        ));
    }
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    add_files(&root, "", &mut files)?;
    files.sort();
    Ok(files)
}

fn add_files(
    directory: &Path,
    prefix: &str,
    files: &mut Vec<(String, PathBuf)>,
) -> Result<(), NetworkError> {
    let entries = fs::read_dir(directory).map_err(|error| unreadable(directory, &error))?;
    for entry in entries {
        let entry = entry.map_err(|error| unreadable(directory, &error))?;
        let path = entry.path();
        let Ok(name) = entry.file_name().into_string() else {
            return Err(path_refused(&path, "the name is not UTF-8"));
        };
        let in_site = format!("{prefix}{name}");
        // Checked for directories as well, which bounds how deep this goes.
        validate_path(&in_site)?;
        // Of the entry itself: a symbolic link is not followed.
        let kind = entry
            .file_type()
            .map_err(|error| unreadable(&path, &error))?;
        if kind.is_dir() {
            add_files(&path, &format!("{in_site}/"), files)?;
        } else if kind.is_file() {
            if files.len() >= MAX_TREE_ENTRIES {
                return Err(NetworkError::new(
                    NetworkCode::SiteTooLarge,
                    format!("there are more than {MAX_TREE_ENTRIES} files"),
                ));
            }
            files.push((in_site, path));
        } else if kind.is_symlink() {
            return Err(path_refused(&path, "this is a symbolic link"));
        } else {
            return Err(path_refused(&path, "this is not a regular file"));
        }
    }
    Ok(())
}

fn list(directory: &Path, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let local = Local::load(directory)?;
    let mut sites: Vec<ListedSite> = Vec::new();
    for site in local.book.sites() {
        let newest = local.book.newest(&site).map(|(record, _)| record);
        let title = newest
            .map(|record| record.title.as_str())
            .or_else(|| local.book.created_title(&site))
            .unwrap_or_default();
        sites.push(ListedSite {
            site,
            names: local.names(&site),
            title: title.to_owned(),
            seq: newest.map(|record| record.seq),
            root: newest.map(|record| record.root),
            own: site_key_path(directory, &site).exists(),
            withdrawn: newest.is_some() && local.book.current(&site).is_none(),
            kept_withdrawn: local
                .pins
                .iter()
                .any(|pin| pin.reason.site() == site && local.is_withdrawn(pin)),
        });
    }
    if json {
        return emit_json(
            out,
            &ListReport {
                schema_version: SCHEMA_VERSION,
                kind: "sites",
                sites,
            },
        );
    }
    if sites.is_empty() {
        return emit(out, "No site is known.\n");
    }
    let mut text = String::new();
    for site in &sites {
        let version = match site.seq {
            Some(seq) => format!("version {seq}"),
            None => "not published yet".to_owned(),
        };
        let mut notes: Vec<String> = vec![version];
        if site.own {
            notes.push("own".to_owned());
        }
        if site.withdrawn {
            notes.push("withdrawn".to_owned());
        }
        if site.kept_withdrawn {
            notes.push("your copy is kept".to_owned());
        }
        if !site.names.is_empty() {
            notes.push(format!("named {}", site.names.join(", ")));
        }
        text.push_str(&format!(
            "{}\n  {} [{}]\n",
            site.site,
            site.title,
            notes.join("; ")
        ));
    }
    emit(out, &text)
}

/// What can be said of the inside of a version.
struct Contents {
    title: String,
    sealed: Option<SealedReport>,
    files: Vec<ListedFile>,
}

fn contents(local: &Local<'_>, record: &SiteRecord) -> Result<Contents, NetworkError> {
    let Some(sealed) = &record.sealed else {
        let tree = local.tree(record)?;
        return Ok(Contents {
            title: record.title.clone(),
            sealed: None,
            files: tree
                .entries
                .into_iter()
                .map(|entry| ListedFile {
                    path: entry.path,
                    size: entry.size,
                    media_type: entry.media_type,
                })
                .collect(),
        });
    };
    let key = local.read_key(record)?;
    let report = SealedReport {
        epoch: sealed.epoch,
        readable: key.is_some(),
    };
    let Some(key) = key else {
        return Ok(Contents {
            title: String::new(),
            sealed: Some(report),
            files: Vec::new(),
        });
    };
    let version = SealedVersion::open(&local.store, record, &key)?;
    let files = version.files().iter().map(|file| ListedFile {
        path: file.path().to_owned(),
        size: file.size(),
        media_type: file.media_type().to_owned(),
    });
    Ok(Contents {
        title: version.title().to_owned(),
        sealed: Some(report),
        files: files.collect(),
    })
}

fn show(directory: &Path, site: &str, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let local = Local::load(directory)?;
    let record = local.record(site)?;
    let site = record.site;
    let walk = Walk::of_version(&local.store, &record)?;
    let contents = contents(&local, &record)?;
    let report = ShowReport {
        schema_version: SCHEMA_VERSION,
        kind: "site",
        site,
        names: local.names(&site),
        seq: record.seq,
        root: record.root,
        title: contents.title,
        sealed: contents.sealed,
        published_at: record.published_at,
        withdrawn: local.book.current(&site).is_none(),
        complete: walk.first_missing(&local.store).is_none(),
        history: local.book.history(&site).len(),
        files: contents.files,
    };
    if json {
        return emit_json(out, &report);
    }
    let standing = match (report.withdrawn, report.complete) {
        (true, true) => "withdrawn by its publisher; the copy here is complete",
        (true, false) => "withdrawn by its publisher",
        (false, true) => "complete",
        (false, false) => "parts are missing",
    };
    let mut text = format!(
        "Site:    {}\nTitle:   {}\nVersion: {} ({standing})\nRoot:    {}\nHistory: {} versions\n",
        report.site, report.title, report.seq, report.root, report.history
    );
    if let Some(sealed) = &report.sealed {
        let key = if sealed.readable {
            "its key is here"
        } else {
            "its key is not here, so its title and files are not known"
        };
        text.push_str(&format!("Sealed:  epoch {}; {key}\n", sealed.epoch));
    }
    for file in &report.files {
        text.push_str(&format!("{:>12}  {}\n", file.size, file.path));
    }
    emit(out, &text)
}

fn set_name(
    directory: &Path,
    name: &str,
    site: &str,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let mut local = Local::load(directory)?;
    let site = local.book.resolve(site)?;
    local.book.set_name(name, site)?;
    local.save_book()?;
    if json {
        return emit_json(
            out,
            &NameReport {
                schema_version: SCHEMA_VERSION,
                kind: "site-name",
                name,
                site,
            },
        );
    }
    emit(
        out,
        &format!("On this computer, {name} now stands for {site}.\n"),
    )
}

fn export(
    directory: &Path,
    site: &str,
    target: &Path,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let local = Local::load(directory)?;
    let site = local.book.resolve(site)?;
    let record = package::export(&local.store, &local.book, &site, target)?;
    print_version("site-exported", &record, json, out)
}

fn import(
    directory: &Path,
    source: &Path,
    replace_readable: bool,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let mut local = Local::load(directory)?;
    let keys = SealedKeys::load(&directory.join(StateFile::SealedKeys.as_str()))?;
    let record = package::import(
        source,
        &mut local.store,
        &mut local.book,
        &mut local.pins,
        &keys,
        replace_readable,
        now()?,
    )?;
    local.save_book()?;
    local.save_pins()?;
    print_version("site-imported", &record, json, out)
}

fn unpin(directory: &Path, site: &str, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let mut local = Local::load(directory)?;
    let site = local.book.resolve(site)?;
    let reason = PinReason::Fetched { site };
    if !local.pins.drop_where(|pin| pin.reason == reason) {
        return Err(Failure::Coded(NetworkError::new(
            NetworkCode::SiteUnknown,
            format!("{site} was not fetched or imported here"),
        )));
    }
    local.save_pins()?;
    let freed_bytes = collect_garbage(&mut local.store, &local.pins)?;
    if json {
        return emit_json(
            out,
            &UnpinnedReport {
                schema_version: SCHEMA_VERSION,
                kind: "site-unpinned",
                site,
                freed_bytes,
            },
        );
    }
    emit(
        out,
        &format!("Your copy of {site} was given up, which freed {freed_bytes} bytes.\n"),
    )
}

fn cat(
    directory: &Path,
    site: &str,
    path: &str,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let local = Local::load(directory)?;
    let record = local.record(site)?;
    if record.sealed.is_some() {
        return cat_sealed(&local, &record, path, json, out);
    }
    let tree = local.tree(&record)?;
    let Some(entry) = tree.find(path) else {
        return Err(no_file(path, &record));
    };
    if json {
        return emit_json(
            out,
            &FileReport {
                schema_version: SCHEMA_VERSION,
                kind: "site-file",
                site: record.site,
                path: &entry.path,
                size: entry.size,
                media_type: &entry.media_type,
                file: Some(entry.file),
            },
        );
    }
    let manifest = FileManifest::from_bytes(&local.blob(&entry.file)?)?;
    // Verified as a whole first, so that nothing is printed of a file that is
    // not complete. Each chunk is verified again when it is printed.
    for chunk in &manifest.chunks {
        local.blob(chunk)?;
    }
    for chunk in &manifest.chunks {
        let bytes = local.blob(chunk)?;
        out.write_all(&bytes)
            .map_err(|error| Failure::Output(error.to_string()))?;
    }
    Ok(())
}

fn no_file(path: &str, record: &SiteRecord) -> Failure {
    Failure::Coded(NetworkError::new(
        NetworkCode::SiteFileUnknown,
        format!("{path:?} is not in version {}", record.seq),
    ))
}

fn cat_sealed(
    local: &Local<'_>,
    record: &SiteRecord,
    path: &str,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let Some(key) = local.read_key(record)? else {
        return Err(Failure::Coded(NetworkError::new(
            NetworkCode::SealKeyMissing,
            format!("there is no key for version {}", record.seq),
        )));
    };
    let version = SealedVersion::open(&local.store, record, &key)?;
    let Some(file) = version.find(path) else {
        return Err(no_file(path, record));
    };
    if json {
        return emit_json(
            out,
            &FileReport {
                schema_version: SCHEMA_VERSION,
                kind: "site-file",
                site: record.site,
                path: file.path(),
                size: file.size(),
                media_type: file.media_type(),
                file: None,
            },
        );
    }
    // As for an open site: nothing is printed of a file that is not complete.
    version.read_file(&local.store, file, &mut io::sink())?;
    version.read_file(&local.store, file, out)?;
    Ok(())
}

fn key_export(
    directory: &Path,
    site: &str,
    file: &Path,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let local = Local::load(directory)?;
    let site = local.book.resolve(site)?;
    let secret = site_key(directory, &site)?;
    write_new_site_key(file, &secret)?;
    print_key("site-key-exported", &secret, json, out)
}

fn key_import(
    directory: &Path,
    file: &Path,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    let mut local = Local::load(directory)?;
    let secret = load_site_key(file)?;
    let site = secret.site_id();
    write_new_site_key(&site_key_path(directory, &site), &secret)?;
    // So that it is in the list, also before anything of it is here.
    if local.book.created_title(&site).is_none() {
        local.book.created(site, "");
        local.save_book()?;
    }
    print_key("site-key-imported", &secret, json, out)
}

fn store_status(directory: &Path, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let local = Local::load(directory)?;
    let settings = Settings::load(&directory.join(StateFile::Settings.as_str()))?;
    let mut hosted: u64 = 0;
    let mut peers: Vec<_> = local
        .pins
        .iter()
        .filter_map(|pin| match pin.reason {
            PinReason::Hosted { for_peer, .. } => Some(for_peer),
            PinReason::Published { .. } | PinReason::Fetched { .. } => None,
        })
        .collect();
    peers.sort_unstable();
    peers.dedup();
    for peer in peers {
        let walk = local.pins.walk_hosted(&local.store, &peer)?;
        hosted = hosted.saturating_add(walk.size(&local.store));
    }
    let report = StoreReport {
        schema_version: SCHEMA_VERSION,
        kind: "store",
        bytes: local.store.total_bytes()?,
        blobs: local.store.ids()?.len(),
        pins: local
            .pins
            .iter()
            .map(|pin| ListedPin {
                pin: *pin,
                withdrawn: local.is_withdrawn(pin),
            })
            .collect(),
        hosted_bytes: hosted,
        hosting_enabled: settings.hosting_enabled,
        hosting_quota_bytes: settings.hosting_quota_bytes,
        hosting_quota_per_peer_bytes: settings.hosting_quota_per_peer_bytes,
    };
    if json {
        return emit_json(out, &report);
    }
    let hosting = if report.hosting_enabled { "on" } else { "off" };
    let mut text = format!(
        "Stored:  {} bytes in {} blobs\nHosting: {hosting}, {} of {} bytes used, {} for each node\n\
         Pins:    {}\n",
        report.bytes,
        report.blobs,
        report.hosted_bytes,
        report.hosting_quota_bytes,
        report.hosting_quota_per_peer_bytes,
        report.pins.len()
    );
    for listed in &report.pins {
        let why = match listed.pin.reason {
            PinReason::Published { site } => format!("published: {site}"),
            PinReason::Fetched { site } => format!("fetched: {site}"),
            PinReason::Hosted { site, for_peer } => format!("hosted for {for_peer}: {site}"),
        };
        let note = if listed.withdrawn {
            " (withdrawn, not given to anybody)"
        } else {
            ""
        };
        text.push_str(&format!("  {why}{note}\n"));
    }
    emit(out, &text)
}

fn store_gc(directory: &Path, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let mut local = Local::load(directory)?;
    let freed_bytes = collect_garbage(&mut local.store, &local.pins)?;
    if json {
        return emit_json(
            out,
            &GarbageReport {
                schema_version: SCHEMA_VERSION,
                kind: "store-gc",
                freed_bytes,
            },
        );
    }
    emit(
        out,
        &format!("{freed_bytes} bytes were freed on this computer.\n"),
    )
}
