// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The gateway: a browser on this computer reads sites from the store at
//! `http://<site id>.localhost:<port>/`.
//!
//! It is off unless the daemon was started with `--gateway`. It answers `GET`
//! and `HEAD` with the files of sites and does nothing else: there is no page
//! of its own, no list of sites and no way to change anything.
//!
//! # Who can reach it
//!
//! It listens on a loopback address and refuses to start on any other
//! ([`check_address`]), so no other computer reaches it directly. Every
//! program and every user of this computer does.
//!
//! That leaves the pages that the browser has open from elsewhere. A page of
//! `example.com` can let its own name point to 127.0.0.1 (DNS rebinding) and
//! would then read what the gateway answers, because for the browser it is
//! still the same origin. The browser sends the name it believes to be talking
//! to in the `Host` line, and a page cannot change that. So **the check of the
//! host name (`subject_of` below) is what keeps other pages out**: the name has to
//! be exactly the identifier of a site, or a name of the ledger (see below),
//! and `.localhost`, and a port, if there
//! is one, has to be the port of the gateway. No page of somebody else has
//! such a name.
//!
//! # By name
//!
//! If the daemon follows a ledger of names, `http://<name>.localhost:<port>/`
//! shows the site the name shows. A name has two labels or more and a site
//! identifier is one, so there is no doubt which is meant; a name in which one
//! label is the identifier of a site is refused. The ending `.localhost` is
//! checked as before, so this opens nothing for the pages of others.
//!
//! What a name shows is asked anew for each request ([`Names::look_up`]). If the
//! witnesses have not confirmed for too long what is known here, the answer is
//! 503 and not the site it was: the name could be somebody else's by now. A
//! name can show one version of a site. Then that one is served, or none.
//! Nothing is fetched because of a request.
//!
//! **What this does not solve:** a browser keeps cookies and storage for an
//! origin, and the origin is the name. After a name changed hands, the site of
//! the new owner can read what the one of the old owner stored in this browser.
//!
//! Each site is an origin of its own, so sites are kept apart by the browser
//! like any two web sites: they do not share cookies or storage and do not
//! read each other's pages.
//!
//! | Request | Answer |
//! |---|---|
//! | not HTTP in the strict form described at `parse` below; no `Host` or several; a target that is not a path; a body; a path that is refused | 400 |
//! | a version other than HTTP/1.1 | 505 |
//! | a method other than `GET` and `HEAD` | 405 |
//! | a `Host` that is neither `<site id>.localhost` nor `<name>.localhost`, or has another port | 421 |
//! | a head above 8 KiB or 50 lines | 431 |
//! | a head that is not complete after 10 seconds | 408 |
//! | a site that is not here, not the person's own copy, or withdrawn; a file that is not in it; a name that shows nothing that is here | 404 |
//! | a name, while it is not confirmed often enough what is known about names | 503 |
//!
//! A **sealed site** is one that is not here, also on a computer that has its
//! key: every user and every program of the computer can read what is served
//! here, and it was sealed against exactly those. The answer is the same as for
//! a site that this computer does not know, so nobody learns from it that there
//! is one. The log says why, with `TUR-NETWORK-SEAL-009`.
//!
//! After each of them but 404 and 503 the connection is closed. None of them has
//! anything of a site in it.
//!
//! # What is served
//!
//! The newest version of the sites that the person published, fetched or
//! imported ([`crate::sites::browsable`]). What is kept for others is not
//! served, because the person never chose to read it. The daemon puts this
//! list into a [`watch`] channel whenever its site book or its pins change,
//! and a request looks at the latest one. So **no request ever reaches the
//! task that owns the node**, and a browser cannot keep the node from its
//! work; it can only use some of the threads that read files.
//!
//! A path is looked up among the names in the tree manifest of the version. It
//! is never made into a path of the file system. A blob is read as a whole and
//! compared with its identifier before one byte of it is sent. If that fails
//! in the middle of a file, the connection is closed before the announced
//! length is reached, which a browser treats as a failed download.
//!
//! If a new version takes the place of the one that is being read, the old
//! blobs can be deleted meanwhile, and the download fails in the same way.
//!
//! The `Content-Type` is chosen here by the ending of the name. What the
//! publisher claims in the manifest is not used.
//!
//! # Why no HTTP library
//!
//! hyper is in the dependency tree because of iroh, and its server part because
//! of the relay that the tests start. Using that here would mean a dependency
//! of this crate that the daemon does not have yet, and the rules above would
//! still have to be written on top of it: hyper accepts targets, repeated lines
//! and host names that are refused here. What is needed is one kind of request without a body, up to
//! 8 KiB. That is small enough to be read in one piece (`parse`) and to be
//! tested line by line, and everything that is not expected is refused.
//!
//! `Range` is ignored, which the standard allows: the answer is the whole
//! file. There is no `Date`.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};
use tokio::task::{JoinSet, spawn_blocking};
use tokio::time::{Instant, sleep, timeout, timeout_at};
use tur_names::Name;
use tur_network::blobstore::{BlobStore, DirStore};
use tur_network::content::{FileManifest, TreeManifest, media_type_for, validate_path};
use tur_network::{ContentId, NetworkCode, SiteId};

use crate::errors::{Failure, ShellCode};
use crate::log::{Field, Level, Logger, now_ms, utc};
use crate::names::{LookUp, Names};
use crate::sites::Readable;

/// The sites that are served.
pub type Browsable = BTreeMap<SiteId, Readable>;

/// How many bytes the request line and the header lines may have together,
/// with their line ends.
pub const MAX_HEAD: usize = 8 * 1024;

/// How many header lines a request may have.
pub const MAX_HEADERS: usize = 50;

/// How many connections there may be at once. Further ones wait.
pub const MAX_CONNECTIONS: usize = 64;

/// How many requests are answered on one connection.
const MAX_REQUESTS: usize = 100;

/// How long the head of a request may take to arrive.
const READ_DEADLINE: Duration = Duration::from_secs(10);

/// How long a connection may be without a request between two of them.
const IDLE: Duration = Duration::from_secs(5);

/// How long the browser may take to accept [`PIECE`] bytes.
const WRITE_TIMEOUT: Duration = Duration::from_secs(60);

/// How many bytes are given to the system at once.
const PIECE: usize = 16 * 1024;

/// How often the log says at most that one sealed site was asked for. Every
/// program of the computer can ask, and none should fill the log.
const SEALED_LOG: Duration = Duration::from_secs(60);

/// What a directory shows.
const INDEX: &str = "index.html";

/// Sent with every answer.
const COMMON_HEADERS: &str = "X-Content-Type-Options: nosniff\r\n\
     Content-Security-Policy: default-src 'self'; frame-ancestors 'none'; base-uri 'self'; \
     form-action 'self'\r\n\
     Referrer-Policy: no-referrer\r\n\
     Cross-Origin-Resource-Policy: same-origin\r\n\
     Cache-Control: no-cache\r\n";

/// Refuses an address that other computers could reach.
///
/// # Errors
///
/// [`ShellCode::GatewayNotLoopback`].
pub fn check_address(address: &SocketAddr) -> Result<(), Failure> {
    if address.ip().is_loopback() {
        return Ok(());
    }
    Err(Failure::new(
        ShellCode::GatewayNotLoopback,
        format!("{address} is not a loopback address"),
    ))
}

/// The gateway, listening.
#[derive(Debug)]
pub struct Gateway {
    listener: TcpListener,
    address: SocketAddr,
}

/// What every connection needs.
#[derive(Debug)]
struct Shared {
    port: u16,
    directory: PathBuf,
    sites: watch::Receiver<Arc<Browsable>>,
    /// The sealed sites this computer knows. They are not among `sites`.
    sealed: watch::Receiver<Arc<BTreeSet<SiteId>>>,
    names: Option<Names>,
    logger: Logger,
    /// When the log has last said that one of them was asked for.
    told: Mutex<BTreeMap<SiteId, Instant>>,
}

impl Shared {
    /// Writes to the log that a site was asked for that is not served because
    /// it is sealed. Does nothing for any other.
    fn note_sealed(&self, site: &SiteId) {
        if !self.sealed.borrow().contains(site) {
            return;
        }
        let now = Instant::now();
        {
            let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
            let last = told.get(site).copied();
            if last.is_some_and(|last| now.duration_since(last) < SEALED_LOG) {
                return;
            }
            told.insert(*site, now);
        }
        let name = site.to_string();
        let code = NetworkCode::SealGatewayClosed;
        let fields = [
            ("site", Field::Text(&name)),
            ("code", Field::Text(code.as_str())),
        ];
        self.logger.write(Level::Info, "gateway_refused", &fields);
    }
}

impl Gateway {
    /// Opens the socket.
    ///
    /// # Errors
    ///
    /// [`ShellCode::GatewayNotLoopback`] and [`ShellCode::GatewayFailed`].
    pub async fn bind(address: SocketAddr) -> Result<Gateway, Failure> {
        check_address(&address)?;
        let failed = |error: std::io::Error| {
            Failure::new(ShellCode::GatewayFailed, format!("{address}: {error}"))
        };
        let listener = TcpListener::bind(address).await.map_err(failed)?;
        let address = listener.local_addr().map_err(failed)?;
        Ok(Gateway { listener, address })
    }

    /// Where it listens.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Serves browsers until it is cancelled. `directory` is the state
    /// directory, with the store in it, `sealed` are the sealed sites that are
    /// known here and never served, and `names` is the way to the ledger of
    /// names, if there is one.
    pub async fn serve(
        self,
        directory: PathBuf,
        sites: watch::Receiver<Arc<Browsable>>,
        sealed: watch::Receiver<Arc<BTreeSet<SiteId>>>,
        names: Option<Names>,
        logger: Logger,
    ) {
        let shared = Arc::new(Shared {
            port: self.address.port(),
            directory,
            sites,
            sealed,
            names,
            logger,
            told: Mutex::default(),
        });
        let places = Arc::new(Semaphore::new(MAX_CONNECTIONS));
        let mut connections: JoinSet<()> = JoinSet::new();
        loop {
            let Ok(place) = Arc::clone(&places).acquire_owned().await else {
                return;
            };
            while connections.try_join_next().is_some() {}
            let Ok((stream, _)) = self.listener.accept().await else {
                // Such as too many open files. It may pass.
                sleep(Duration::from_millis(100)).await;
                continue;
            };
            let shared = Arc::clone(&shared);
            connections.spawn(async move {
                converse(stream, &shared).await;
                drop(place);
            });
        }
    }
}

// ----- The request ------------------------------------------------------

/// What an answer begins with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Fine,
    Moved,
    NotModified,
    BadRequest,
    NotFound,
    MethodNotAllowed,
    Timeout,
    Misdirected,
    TooLarge,
    Damaged,
    Unconfirmed,
    WrongVersion,
}

impl Status {
    /// The number and the usual words.
    const fn as_str(self) -> &'static str {
        match self {
            Status::Fine => "200 OK",
            Status::Moved => "308 Permanent Redirect",
            Status::NotModified => "304 Not Modified",
            Status::BadRequest => "400 Bad Request",
            Status::NotFound => "404 Not Found",
            Status::MethodNotAllowed => "405 Method Not Allowed",
            Status::Timeout => "408 Request Timeout",
            Status::Misdirected => "421 Misdirected Request",
            Status::TooLarge => "431 Request Header Fields Too Large",
            Status::Damaged => "500 Internal Server Error",
            Status::Unconfirmed => "503 Service Unavailable",
            Status::WrongVersion => "505 HTTP Version Not Supported",
        }
    }

    /// What a person reads.
    const fn message(self) -> &'static str {
        match self {
            Status::NotFound => "This computer has no such site, or there is no such file in it.\n",
            Status::Misdirected => {
                "The gateway answers only for http://<site identifier>.localhost and \
                 http://<name>.localhost with its own port.\n"
            }
            Status::Damaged => {
                "The copy of this site on this computer is damaged. Fetch the site again.\n"
            }
            _ => "The gateway cannot answer this request.\n",
        }
    }
}

/// An answer that is not a file, and what a person reads.
#[derive(Debug)]
struct Refusal {
    status: Status,
    message: String,
}

impl Refusal {
    fn new(status: Status, failure: &Failure) -> Refusal {
        Refusal {
            status,
            message: format!("{}\n{}\n", failure.message, failure.code),
        }
    }
}

impl From<Status> for Refusal {
    fn from(status: Status) -> Refusal {
        Refusal {
            status,
            message: status.message().to_owned(),
        }
    }
}

/// What a `Host` line names.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Subject {
    Site(SiteId),
    Name(Name),
}

/// A request that can be answered.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asked {
    subject: Subject,
    /// `HEAD`: the answer has no body.
    head_only: bool,
    /// The path in the site, without the slash at the beginning. For a
    /// directory, the path of its [`INDEX`].
    path: String,
    /// The target ended with a slash or was only one.
    directory: bool,
    /// The target as it was sent.
    target: String,
    if_none_match: String,
    close: bool,
}

/// Where the head of a request ends in what was read, without the empty line.
/// `None` if there is more to come.
fn head_end(read: &[u8]) -> Result<Option<usize>, Status> {
    for (position, byte) in read.iter().enumerate() {
        if *byte != b'\n' {
            continue;
        }
        let before = &read[..position];
        if before.last() != Some(&b'\r') {
            return Err(Status::BadRequest);
        }
        if position >= MAX_HEAD {
            return Err(Status::TooLarge);
        }
        if before.ends_with(b"\r\n\r") {
            return Ok(Some(position - 3));
        }
    }
    if read.len() >= MAX_HEAD {
        return Err(Status::TooLarge);
    }
    Ok(None)
}

fn is_token(text: &str) -> bool {
    let known = |byte: u8| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte);
    !text.is_empty() && text.bytes().all(known)
}

/// Reads the head of a request, without the empty line at its end. `port` is
/// the one of the gateway.
///
/// Only one form is accepted: lines that end with CR and LF, one space
/// between the parts of the first line, no line that continues the one before
/// it, no space between a name and its colon, and no control characters.
fn parse(head: &[u8], port: u16) -> Result<Asked, Status> {
    // Other bytes than ASCII can be in a cookie. They do not matter there, and
    // they are refused wherever something is read.
    let text = String::from_utf8_lossy(head);
    let mut lines = text.split("\r\n");
    let first = lines.next().unwrap_or_default();
    let mut parts = first.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Status::BadRequest);
    };
    if !is_token(method) || !target.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(Status::BadRequest);
    }

    let mut hosts: Vec<&str> = Vec::new();
    let mut if_none_match = String::new();
    let mut close = false;
    let mut has_body = false;
    let mut count = 0;
    for line in lines {
        count += 1;
        if count > MAX_HEADERS {
            return Err(Status::TooLarge);
        }
        // A name that is not a token includes a line that begins with a space.
        let Some((name, value)) = line.split_once(':') else {
            return Err(Status::BadRequest);
        };
        let allowed = |character: char| !character.is_control() || character == '\t';
        if !is_token(name) || !value.chars().all(allowed) {
            return Err(Status::BadRequest);
        }
        let value = value.trim_matches([' ', '\t']);
        match name.to_ascii_lowercase().as_str() {
            "host" => hosts.push(value),
            "if-none-match" => {
                if_none_match.push_str(value);
                if_none_match.push(',');
            }
            "connection" => {
                close |= value
                    .split(',')
                    .any(|option| option.trim().eq_ignore_ascii_case("close"));
            }
            "transfer-encoding" => has_body = true,
            "content-length" => has_body |= value != "0",
            _ => {}
        }
    }

    if version != "HTTP/1.1" {
        let known = version.starts_with("HTTP/");
        return Err(if known {
            Status::WrongVersion
        } else {
            Status::BadRequest
        });
    }
    let head_only = match method {
        "GET" => false,
        "HEAD" => true,
        _ => return Err(Status::MethodNotAllowed),
    };
    if has_body {
        return Err(Status::BadRequest);
    }
    let [host] = hosts.as_slice() else {
        return Err(Status::BadRequest);
    };
    let subject = subject_of(host, port)?;
    let (path, directory) = path_of(target)?;
    Ok(Asked {
        subject,
        head_only,
        path,
        directory,
        target: target.to_owned(),
        if_none_match,
        close,
    })
}

/// The site or the name in a `Host` line.
///
/// The forms that are accepted are `<site id>.localhost` and `<name>.localhost`
/// with a name as the ledger writes it, and optionally `:`
/// with the port of the gateway as it is usually written. Names have no upper
/// or lower case in DNS, and browsers send them in lower case, which is also
/// how an identifier is written; so the name is compared in lower case. A dot
/// at the end, another ending, `localhost` alone and an address are refused.
/// So is one label that is not a site, and a name with a label that is one,
/// which nobody would tell apart from the site.
fn subject_of(host: &str, port: u16) -> Result<Subject, Status> {
    let (name, given) = match host.split_once(':') {
        Some((name, given)) => (name, Some(given)),
        None => (host, None),
    };
    if given.is_some_and(|given| given != port.to_string()) {
        return Err(Status::Misdirected);
    }
    let name = name.to_ascii_lowercase();
    let subject = name.strip_suffix(".localhost").ok_or(Status::Misdirected)?;
    if let Ok(site) = subject.parse::<SiteId>() {
        return Ok(Subject::Site(site));
    }
    let name = Name::parse(subject).map_err(|_| Status::Misdirected)?;
    if name.labels().any(|label| label.parse::<SiteId>().is_ok()) {
        return Err(Status::Misdirected);
    }
    Ok(Subject::Name(name))
}

/// The path in the site that a target names, and whether it names a directory.
///
/// Each part between two slashes is decoded once. What then is empty, `.` or
/// `..`, or has a slash, a backslash or a control character in it, is
/// refused and not corrected.
fn path_of(target: &str) -> Result<(String, bool), Status> {
    let path = target.split('?').next().unwrap_or_default();
    // Also the forms `http://…`, `name:port` and `*`.
    let Some(path) = path.strip_prefix('/') else {
        return Err(Status::BadRequest);
    };
    if path.contains('#') {
        return Err(Status::BadRequest);
    }
    let mut names: Vec<String> = Vec::new();
    let mut parts = path.split('/').peekable();
    let mut directory = false;
    while let Some(part) = parts.next() {
        if part.is_empty() && parts.peek().is_none() {
            directory = true;
            names.push(INDEX.to_owned());
            break;
        }
        let name = decode(part).ok_or(Status::BadRequest)?;
        if name.contains('/') {
            return Err(Status::BadRequest);
        }
        names.push(name);
    }
    let path = names.join("/");
    // The rules for the names in a site refuse all the rest.
    validate_path(&path).map_err(|_| Status::BadRequest)?;
    Ok((path, directory))
}

/// Replaces `%` and two digits by the byte they stand for, once.
fn decode(part: &str) -> Option<String> {
    let mut decoded: Vec<u8> = Vec::with_capacity(part.len());
    let mut bytes = part.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            decoded.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            decoded.push(byte);
        }
    }
    String::from_utf8(decoded).ok()
}

/// Whether the browser has this version of a file already.
fn is_known(if_none_match: &str, etag: &str) -> bool {
    if_none_match.split(',').map(str::trim).any(|known| {
        let known = known.strip_prefix("W/").unwrap_or(known);
        known == "*" || known == etag
    })
}

/// The media type by the ending of the name.
fn content_type(path: &str) -> &'static str {
    match media_type_for(path) {
        // No browser shows it, and it is not a type that is meant to be served.
        "text/markdown" => "application/octet-stream",
        known => known,
    }
}

// ----- The store --------------------------------------------------------

/// What a path is.
#[derive(Debug)]
enum Found {
    File {
        id: ContentId,
        manifest: FileManifest,
    },
    /// There is nothing with this name, but a directory that has an index.
    Directory,
}

/// Finds a path in a version of a site.
fn look_up(store: &DirStore, root: &ContentId, asked: &Asked) -> Result<Found, Status> {
    let tree = blob(store, root)?;
    let tree = TreeManifest::from_bytes(&tree).map_err(|_| Status::Damaged)?;
    let Some(entry) = tree.find(&asked.path) else {
        let index = format!("{}/{INDEX}", asked.path);
        if !asked.directory && tree.find(&index).is_some() {
            return Ok(Found::Directory);
        }
        return Err(Status::NotFound);
    };
    let manifest = blob(store, &entry.file)?;
    let manifest = FileManifest::from_bytes(&manifest).map_err(|_| Status::Damaged)?;
    Ok(Found::File {
        id: entry.file,
        manifest,
    })
}

/// A whole blob. The store compares it with its identifier.
fn blob(store: &DirStore, id: &ContentId) -> Result<Vec<u8>, Status> {
    match store.get(id) {
        Ok(Some(bytes)) => Ok(bytes),
        Ok(None) | Err(_) => Err(Status::Damaged),
    }
}

/// Reads from the store in a thread where that may take a while.
async fn read_store<T, F>(directory: &Path, work: F) -> Result<T, Status>
where
    T: Send + 'static,
    F: FnOnce(&DirStore) -> Result<T, Status> + Send + 'static,
{
    let directory = directory.to_path_buf();
    spawn_blocking(move || work(&DirStore::new(&directory)))
        .await
        .unwrap_or(Err(Status::Damaged))
}

// ----- The connection ---------------------------------------------------

/// Answers the requests on one connection.
async fn converse(mut stream: TcpStream, shared: &Shared) {
    let mut buffer: Vec<u8> = Vec::new();
    for number in 1..=MAX_REQUESTS {
        let patience = if number == 1 { READ_DEADLINE } else { IDLE };
        let asked = match read_head(&mut stream, &mut buffer, patience).await {
            Ok(Some(head)) => parse(&head, shared.port),
            Ok(None) => return,
            Err(status) => Err(status),
        };
        let asked = match asked {
            Ok(asked) => asked,
            Err(status) => {
                if refuse(&mut stream, status, false, true).await {
                    finish(&mut stream).await;
                }
                return;
            }
        };
        let last = asked.close || number == MAX_REQUESTS;
        if !answer(&mut stream, &asked, last, shared).await {
            return;
        }
        if last {
            finish(&mut stream).await;
            return;
        }
    }
}

/// Reads the head of the next request. `None` if the browser has nothing more
/// to ask.
async fn read_head(
    stream: &mut TcpStream,
    buffer: &mut Vec<u8>,
    patience: Duration,
) -> Result<Option<Vec<u8>>, Status> {
    let mut deadline = Instant::now() + patience;
    let mut piece = [0u8; 2048];
    loop {
        if let Some(end) = head_end(buffer)? {
            let head = buffer[..end].to_vec();
            buffer.drain(..end + 4);
            return Ok(Some(head));
        }
        let waiting = buffer.is_empty();
        match timeout_at(deadline, stream.read(&mut piece)).await {
            Ok(Ok(count)) if count > 0 => buffer.extend_from_slice(&piece[..count]),
            Ok(_) => return Ok(None),
            Err(_) if waiting => return Ok(None),
            Err(_) => return Err(Status::Timeout),
        }
        if waiting {
            // It has begun, so now it has the time of a request.
            deadline = Instant::now() + READ_DEADLINE;
        }
    }
}

/// Says that nothing more follows, and gives what the browser may still be
/// sending a moment to arrive. Otherwise the system could throw the answer
/// away before the browser has read it.
async fn finish(stream: &mut TcpStream) {
    let _ = stream.shutdown().await;
    let drain = async {
        let mut ignored = [0u8; 2048];
        for _ in 0..32 {
            if !matches!(stream.read(&mut ignored).await, Ok(count) if count > 0) {
                return;
            }
        }
    };
    let _ = timeout(Duration::from_secs(1), drain).await;
}

/// The beginning of an answer, up to the empty line.
fn answer_head(status: Status, fields: &[(&str, &str)], close: bool) -> String {
    let mut head = format!("HTTP/1.1 {}\r\n{COMMON_HEADERS}", status.as_str());
    if close {
        head.push_str("Connection: close\r\n");
    }
    for (name, value) in fields {
        head.push_str(name);
        head.push_str(": ");
        head.push_str(value);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    head
}

/// An answer without anything of a site. Returns whether it could be written.
async fn refuse(stream: &mut TcpStream, status: Status, head_only: bool, close: bool) -> bool {
    let refusal = Refusal::from(status);
    explain(stream, &refusal, &[], head_only, close).await
}

/// As [`refuse`], with words and lines of its own.
async fn explain(
    stream: &mut TcpStream,
    refusal: &Refusal,
    lines: &[(&str, &str)],
    head_only: bool,
    close: bool,
) -> bool {
    let status = refusal.status;
    let message = refusal.message.as_str();
    let length = message.len().to_string();
    let mut fields = vec![
        ("Content-Type", "text/plain; charset=utf-8"),
        ("Content-Length", length.as_str()),
    ];
    fields.extend_from_slice(lines);
    if status == Status::MethodNotAllowed {
        fields.push(("Allow", "GET, HEAD"));
    }
    let mut text = answer_head(status, &fields, close);
    if !head_only {
        text.push_str(message);
    }
    write(stream, text.as_bytes()).await
}

async fn write(stream: &mut TcpStream, bytes: &[u8]) -> bool {
    for piece in bytes.chunks(PIECE) {
        let written = timeout(WRITE_TIMEOUT, stream.write_all(piece)).await;
        if !matches!(written, Ok(Ok(()))) {
            return false;
        }
    }
    true
}

/// The version of a site that a request is about.
struct Place {
    root: ContentId,
    /// What to tell about the name, if one was asked for.
    lines: Vec<(&'static str, String)>,
}

/// Finds the version of a site that a request is about.
async fn find(subject: &Subject, shared: &Shared) -> Result<Place, Refusal> {
    match subject {
        Subject::Site(site) => {
            let sites = shared.sites.borrow();
            let readable = sites.get(site).ok_or_else(|| {
                shared.note_sealed(site);
                Status::NotFound
            })?;
            Ok(Place {
                root: readable.root,
                lines: Vec::new(),
            })
        }
        Subject::Name(name) => find_by_name(name, shared).await,
    }
}

async fn find_by_name(name: &Name, shared: &Shared) -> Result<Place, Refusal> {
    let Some(names) = &shared.names else {
        return Err(Status::NotFound.into());
    };
    let found = names
        .look_up(name.clone())
        .await
        .map_err(|failure| Refusal::new(Status::Unconfirmed, &failure))?;
    let (target, epoch, as_of) = match found {
        LookUp::Shows {
            target,
            epoch,
            as_of,
        } => (target, epoch, as_of),
        LookUp::Stale { since } => {
            let since = match since {
                Some(since) => format!("the last time was at {}", utc(since)),
                None => "not once since the daemon was started".to_owned(),
            };
            let failure = Failure::new(ShellCode::NamesStale, since);
            return Err(Refusal::new(Status::Unconfirmed, &failure));
        }
        LookUp::Nothing(failure) => return Err(Refusal::new(Status::NotFound, &failure)),
    };
    let missing = |code: ShellCode, detail: String| {
        Refusal::new(Status::NotFound, &Failure::new(code, detail))
    };
    let site = target.site;
    let root = {
        let sites = shared.sites.borrow();
        let readable = sites.get(&site).ok_or_else(|| {
            shared.note_sealed(&site);
            missing(ShellCode::NamesSiteMissing, site.to_string())
        })?;
        match target.pin {
            None => Some(readable.root),
            Some(pin) => readable.version(pin.seq, &pin.record_id, now_ms() / 1_000),
        }
    };
    // The record of an older version can be here without its content.
    let root = match (root, target.pin) {
        (Some(root), Some(_)) => {
            let there = read_store(&shared.directory, move |store| {
                Ok(matches!(store.get(&root), Ok(Some(_))))
            });
            there.await?.then_some(root)
        }
        (root, _) => root,
    };
    let root = root.ok_or_else(|| {
        let version = target.pin.map_or(0, |pin| pin.seq);
        missing(
            ShellCode::NamesVersionMissing,
            format!("version {version} of {site}"),
        )
    })?;
    Ok(Place {
        root,
        lines: vec![
            ("TUR-Name", name.to_string()),
            ("TUR-Site", site.to_string()),
            ("TUR-Name-Epoch", epoch.to_string()),
            ("TUR-Names-Verified-As-Of", as_of.to_string()),
        ],
    })
}

/// Answers a request. `false` if the connection is of no use any more.
async fn answer(stream: &mut TcpStream, asked: &Asked, close: bool, shared: &Shared) -> bool {
    let place = match find(&asked.subject, shared).await {
        Ok(place) => place,
        Err(refusal) => return explain(stream, &refusal, &[], asked.head_only, close).await,
    };
    let lines: Vec<(&str, &str)> = place
        .lines
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let root = place.root;
    let found = {
        let asked = asked.clone();
        read_store(&shared.directory, move |store| {
            look_up(store, &root, &asked)
        })
        .await
    };
    let (id, manifest) = match found {
        Ok(Found::File { id, manifest }) => (id, manifest),
        Ok(Found::Directory) => return redirect(stream, asked, &lines, close).await,
        Err(status) => {
            return explain(stream, &status.into(), &lines, asked.head_only, close).await;
        }
    };
    let etag = format!("\"{id}\"");
    if is_known(&asked.if_none_match, &etag) {
        let mut fields = vec![("ETag", etag.as_str())];
        fields.extend_from_slice(&lines);
        let head = answer_head(Status::NotModified, &fields, close);
        return write(stream, head.as_bytes()).await;
    }
    let length = manifest.size.to_string();
    let mut fields = vec![
        ("Content-Type", content_type(&asked.path)),
        ("Content-Length", length.as_str()),
        ("ETag", etag.as_str()),
    ];
    fields.extend_from_slice(&lines);
    let head = answer_head(Status::Fine, &fields, close);
    if asked.head_only {
        return write(stream, head.as_bytes()).await;
    }
    let mut head = Some(head);
    for (position, chunk) in manifest.chunks.iter().enumerate() {
        let chunk = *chunk;
        let bytes = read_store(&shared.directory, move |store| blob(store, &chunk)).await;
        let bytes = match bytes {
            Ok(bytes) if bytes.len() == manifest.chunk_length(position) => bytes,
            // Nothing was sent yet, so the browser can be told.
            _ if head.is_some() => {
                return refuse(stream, Status::Damaged, false, close).await;
            }
            // The length was announced and is not reached.
            _ => return false,
        };
        if let Some(head) = head.take()
            && !write(stream, head.as_bytes()).await
        {
            return false;
        }
        if !write(stream, &bytes).await {
            return false;
        }
    }
    match head {
        // An empty file.
        Some(head) => write(stream, head.as_bytes()).await,
        None => true,
    }
}

/// Sends the browser from `/a` to `/a/`, because the links in the page of a
/// directory would lead to the wrong place otherwise.
async fn redirect(
    stream: &mut TcpStream,
    asked: &Asked,
    lines: &[(&str, &str)],
    close: bool,
) -> bool {
    let (path, query) = match asked.target.split_once('?') {
        Some((path, query)) => (path, format!("?{query}")),
        None => (asked.target.as_str(), String::new()),
    };
    // It begins with one slash and not with two, so it stays on this site.
    let location = format!("{path}/{query}");
    let mut fields = vec![("Location", location.as_str()), ("Content-Length", "0")];
    fields.extend_from_slice(lines);
    let head = answer_head(Status::Moved, &fields, close);
    write(stream, head.as_bytes()).await
}

#[cfg(test)]
mod tests {
    use tur_network::SiteSecret;
    use tur_network::content::CHUNK_SIZE;
    use tur_network::site::TreeBuilder;

    use super::*;
    use crate::testing::Scratch;

    const PORT: u16 = 8088;

    fn site() -> SiteId {
        SiteSecret::from_seed([7; 32]).site_id()
    }

    fn request(first: &str, headers: &[&str]) -> Result<Asked, Status> {
        let mut lines = vec![first];
        lines.extend_from_slice(headers);
        parse(lines.join("\r\n").as_bytes(), PORT)
    }

    /// The answer to `GET` with this target and the right host.
    fn target(target: &str) -> Result<(String, bool), Status> {
        let host = format!("Host: {}.localhost:{PORT}", site());
        request(&format!("GET {target} HTTP/1.1"), &[&host])
            .map(|asked| (asked.path, asked.directory))
    }

    fn host(value: &str) -> Result<Subject, Status> {
        let host = format!("Host: {value}");
        request("GET / HTTP/1.1", &[&host]).map(|asked| asked.subject)
    }

    #[test]
    fn only_loopback_addresses_are_accepted() {
        for good in ["127.0.0.1:0", "127.1.2.3:80", "[::1]:8088"] {
            assert_eq!(check_address(&good.parse().expect("an address")), Ok(()));
        }
        for bad in [
            "0.0.0.0:8088",
            "192.168.1.2:8088",
            "203.0.113.5:8088",
            "[::]:8088",
            "[::ffff:127.0.0.1]:8088",
            "[2001:db8::1]:8088",
        ] {
            let failure = check_address(&bad.parse().expect("an address")).expect_err("refused");
            assert_eq!(failure.code, ShellCode::GatewayNotLoopback.as_str());
        }
    }

    #[test]
    fn the_host_is_exactly_a_site_and_localhost() {
        let id = site().to_string();
        let good = Ok(Subject::Site(site()));
        assert_eq!(host(&format!("{id}.localhost")), good);
        assert_eq!(host(&format!("{id}.localhost:{PORT}")), good);
        // Names have no upper and lower case.
        let upper = id.to_ascii_uppercase();
        assert_eq!(host(&format!("{upper}.LocalHost:{PORT}")), good);
        for wrong in [
            String::new(),
            "localhost".to_owned(),
            format!("localhost:{PORT}"),
            "127.0.0.1".to_owned(),
            format!("127.0.0.1:{PORT}"),
            format!("[::1]:{PORT}"),
            "example.com".to_owned(),
            id.clone(),
            format!("{id}.localhost."),
            format!("{id}.localhost.:{PORT}"),
            format!("{id}.localhost.example.com"),
            format!("{id}.example.com"),
            format!("www.{id}.localhost"),
            format!(".{id}.localhost"),
            format!("{id}..localhost"),
            format!("{id}localhost"),
            format!("{}.localhost", &id[..52]),
            format!("{id}a.localhost"),
            format!("{}1.localhost", &id[..52]),
            "garden.localhost".to_owned(),
            format!("{id}.localhost:"),
            format!("{id}.localhost:80"),
            format!("{id}.localhost:0{PORT}"),
            format!("{id}.localhost:+{PORT}"),
            format!("{id}.localhost:{PORT}:{PORT}"),
            format!("user@{id}.localhost"),
            format!("{id}.localhost/"),
            format!("{id}.localhost, {id}.localhost"),
        ] {
            assert_eq!(host(&wrong), Err(Status::Misdirected), "{wrong:?}");
        }
    }

    #[test]
    fn a_name_has_two_labels_or_more() {
        let id = site().to_string();
        let node = "a".repeat(52);
        let long = "a".repeat(63);
        for name in [
            "mycompany.ai".to_owned(),
            "www.mycompany.tur.alt".to_owned(),
            "a-b.c1".to_owned(),
            // Base32, but not the identifier of a site.
            format!("{node}.alt"),
            format!("{}.alt", &id[1..]),
            format!("{long}.alt"),
        ] {
            let expected = Name::parse(&name).expect("a name");
            let expected = Ok(Subject::Name(expected));
            assert_eq!(host(&format!("{name}.localhost")), expected, "{name}");
            let with_port = format!("{name}.localhost:{PORT}");
            assert_eq!(host(&with_port), expected, "{name}");
            // As for a site: upper case is the same name.
            let upper = format!("{}.LOCALHOST", name.to_ascii_uppercase());
            assert_eq!(host(&upper), expected, "{name}");
        }
        for wrong in [
            "mycompany.ai".to_owned(),
            format!("mycompany.ai:{PORT}"),
            "mycompany.localhost".to_owned(),
            "mycompany.ai.localhost.".to_owned(),
            format!("mycompany.ai.localhost.:{PORT}"),
            "mycompany.ai..localhost".to_owned(),
            ".mycompany.ai.localhost".to_owned(),
            "mycompany..ai.localhost".to_owned(),
            "mycompany.ai.localhost:80".to_owned(),
            "mycompany.ai.localhost.example.com".to_owned(),
            "mycompany.ailocalhost".to_owned(),
            "xn--mycompany-9za.ai.localhost".to_owned(),
            "mycompany.xn--p1ai.localhost".to_owned(),
            "-mycompany.ai.localhost".to_owned(),
            "mycompany-.ai.localhost".to_owned(),
            "my_company.ai.localhost".to_owned(),
            "my%63ompany.ai.localhost".to_owned(),
            "mycomp\u{e4}ny.ai.localhost".to_owned(),
            "user@mycompany.ai.localhost".to_owned(),
            "mycompany.ai.localhost/".to_owned(),
            format!("{long}a.alt.localhost"),
            format!("{}.localhost", ["a"; 128].join(".")),
            format!("{id}.alt.localhost"),
            format!("www.{id}.alt.localhost"),
        ] {
            assert_eq!(host(&wrong), Err(Status::Misdirected), "{wrong:?}");
        }
    }

    #[test]
    fn a_time_is_written_for_people() {
        assert_eq!(utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(utc(951_782_399_999), "2000-02-28 23:59:59 UTC");
        assert_eq!(utc(951_782_400_000), "2000-02-29 00:00:00 UTC");
        assert_eq!(utc(1_798_761_599_000), "2026-12-31 23:59:59 UTC");
    }

    #[test]
    fn there_is_exactly_one_host_line() {
        let line = format!("Host: {}.localhost", site());
        let bad: Result<Asked, Status> = Err(Status::BadRequest);
        assert!(request("GET / HTTP/1.1", &[&line]).is_ok());
        assert_eq!(request("GET / HTTP/1.1", &[]), bad);
        assert_eq!(request("GET / HTTP/1.1", &[&line, &line]), bad);
        let lower = line.to_ascii_lowercase();
        assert_eq!(request("GET / HTTP/1.1", &[&line, &lower]), bad);
        assert_eq!(
            request("GET / HTTP/1.1", &["Host: example.com", &line]),
            bad
        );
    }

    #[test]
    fn a_target_is_a_path_and_decoded_once() {
        let found = |path: &str, directory: bool| -> Result<(String, bool), Status> {
            Ok((path.to_owned(), directory))
        };
        assert_eq!(target("/"), found("index.html", true));
        assert_eq!(target("/?a=/../b"), found("index.html", true));
        assert_eq!(target("/a/b.css"), found("a/b.css", false));
        assert_eq!(target("/a/"), found("a/index.html", true));
        assert_eq!(target("/a%20b%C3%A9.txt?x"), found("a b\u{e9}.txt", false));
        assert_eq!(target("/..."), found("...", false));
        // Decoded once: this is a strange name and not a way out.
        assert_eq!(target("/%252e%252e/a"), found("%2e%2e/a", false));
        for wrong in [
            "http://example.com/",
            "https://example.com",
            "example.com:80",
            "*",
            "index.html",
            "//",
            "//example.com/",
            "/a//b",
            "/a//",
            "/.",
            "/..",
            "/../a",
            "/a/..",
            "/a/../b",
            "/a/./b",
            "/%2e%2e/a",
            "/%2E%2e",
            "/.%2e/a",
            "/%2e",
            "/a%2fb",
            "/a%2F..%2Fb",
            "/a\\b",
            "/%5c",
            "/..%5ca",
            "/a%00",
            "/%0a",
            "/%7f",
            "/%",
            "/%2",
            "/%zz",
            "/%+1",
            "/%ff",
            "/%c0%ae",
            "/a#b",
            "?a",
        ] {
            assert_eq!(target(wrong), Err(Status::BadRequest), "{wrong}");
        }
        let long = format!("/{}", "a/".repeat(2_000));
        assert_eq!(target(&long), Err(Status::BadRequest));
    }

    #[test]
    fn the_first_line_has_one_form() {
        let line = format!("Host: {}.localhost", site());
        for wrong in [
            "",
            "GET",
            "GET /",
            "GET  / HTTP/1.1",
            "GET / HTTP/1.1 ",
            " GET / HTTP/1.1",
            "GET\t/ HTTP/1.1",
            "GET / a HTTP/1.1",
            "G(T / HTTP/1.1",
            "GET /\u{e9} HTTP/1.1",
            "GET /\u{7} HTTP/1.1",
            "GET / http/1.1",
            "GET / FTP/1.1",
        ] {
            assert_eq!(request(wrong, &[&line]), Err(Status::BadRequest), "{wrong}");
        }
        for version in ["HTTP/1.0", "HTTP/2", "HTTP/1.2", "HTTP/0.9"] {
            let first = format!("GET / {version}");
            assert_eq!(request(&first, &[&line]), Err(Status::WrongVersion));
        }
        for method in [
            "POST", "PUT", "DELETE", "OPTIONS", "CONNECT", "TRACE", "get",
        ] {
            let first = format!("{method} / HTTP/1.1");
            assert_eq!(request(&first, &[&line]), Err(Status::MethodNotAllowed));
        }
        let head = request("HEAD / HTTP/1.1", &[&line]).expect("read");
        assert!(head.head_only);
    }

    #[test]
    fn header_lines_have_one_form() {
        let line = format!("Host: {}.localhost", site());
        let with = |other: &str| request("GET / HTTP/1.1", &[&line, other]);
        for good in [
            "Accept: */*",
            "X-Empty:",
            "Cookie: a=\u{e9}\tb",
            "Content-Length: 0",
        ] {
            assert!(with(good).is_ok(), "{good}");
        }
        for wrong in [
            "",
            "Accept",
            "Accept : */*",
            " folded: line",
            "\tfolded: line",
            ": no name",
            "Na me: x",
            "X: a\nHost: b",
            "X: a\rb",
            "X: a\u{0}b",
            "X: a\u{1b}b",
            "Content-Length: 5",
            "Content-Length: 00",
            "Transfer-Encoding: chunked",
        ] {
            assert_eq!(with(wrong), Err(Status::BadRequest), "{wrong:?}");
        }
        assert!(!with("Connection: keep-alive").expect("read").close);
        assert!(with("Connection: x, Close").expect("read").close);

        let mut many = vec![line.as_str()];
        many.resize(MAX_HEADERS, "X: y");
        assert!(request("GET / HTTP/1.1", &many).is_ok());
        many.push("X: y");
        assert_eq!(request("GET / HTTP/1.1", &many), Err(Status::TooLarge));
    }

    #[test]
    fn the_end_of_a_head_is_found() {
        assert_eq!(head_end(b""), Ok(None));
        assert_eq!(head_end(b"GET / HTTP/1.1\r\nA: b\r\n"), Ok(None));
        assert_eq!(head_end(b"GET / HTTP/1.1\r\n\r"), Ok(None));
        assert_eq!(head_end(b"ab\r\n\r\nrest"), Ok(Some(2)));
        assert_eq!(head_end(b"\r\n\r\n"), Ok(Some(0)));
        assert_eq!(head_end(b"ab\n"), Err(Status::BadRequest));
        assert_eq!(head_end(b"ab\r\n\n"), Err(Status::BadRequest));
        let mut long = vec![b'a'; MAX_HEAD - 4];
        assert_eq!(head_end(&long), Ok(None));
        long.extend_from_slice(b"\r\n\r\n");
        assert_eq!(head_end(&long), Ok(Some(MAX_HEAD - 4)));
        long.insert(0, b'a');
        assert_eq!(head_end(&long), Err(Status::TooLarge));
        assert_eq!(head_end(&[b'a'; MAX_HEAD]), Err(Status::TooLarge));
    }

    #[test]
    fn a_known_version_is_recognised() {
        let etag = "\"b1\"";
        for known in ["\"b1\",", "W/\"b1\",", "\"a\", \"b1\",", "*,"] {
            assert!(is_known(known, etag), "{known}");
        }
        for unknown in ["", "\"b2\",", "b1,", "\"b1"] {
            assert!(!is_known(unknown, etag), "{unknown}");
        }
    }

    #[test]
    fn the_type_goes_by_the_ending() {
        for (path, expected) in [
            ("index.html", "text/html"),
            ("a/b.css", "text/css"),
            ("a.js", "text/javascript"),
            ("a.mjs", "text/javascript"),
            ("a.json", "application/json"),
            ("a.svg", "image/svg+xml"),
            ("a.png", "image/png"),
            ("a.JPG", "image/jpeg"),
            ("a.jpeg", "image/jpeg"),
            ("a.gif", "image/gif"),
            ("a.webp", "image/webp"),
            ("a.avif", "image/avif"),
            ("a.ico", "image/x-icon"),
            ("a.woff", "font/woff"),
            ("a.woff2", "font/woff2"),
            ("a.txt", "text/plain"),
            ("a.xml", "application/xml"),
            ("a.wasm", "application/wasm"),
            ("a.pdf", "application/pdf"),
            ("a.mp4", "video/mp4"),
            ("a.webm", "video/webm"),
            ("a.mp3", "audio/mpeg"),
            ("a.ogg", "audio/ogg"),
            ("a.md", "application/octet-stream"),
            ("a.exe", "application/octet-stream"),
            ("html", "application/octet-stream"),
            ("a.html/b", "application/octet-stream"),
        ] {
            assert_eq!(content_type(path), expected, "{path}");
        }
    }

    /// A gateway for one site with a few files, and the file of the second
    /// chunk of the large one.
    async fn start(scratch: &Scratch) -> (SocketAddr, JoinSet<()>, PathBuf) {
        let mut store = DirStore::new(scratch.path());
        let mut builder = TreeBuilder::default();
        let large: Vec<u8> = (0..CHUNK_SIZE + 10).map(|number| number as u8).collect();
        for (path, bytes) in [
            ("index.html", b"<p>start".as_slice()),
            ("empty.txt", b"".as_slice()),
            ("sub/index.html", b"<p>sub".as_slice()),
            ("large.bin", large.as_slice()),
        ] {
            builder.add_bytes(&mut store, path, bytes).expect("stored");
        }
        let root = builder.finish(&mut store).expect("stored");
        let name = ContentId::of(&large[CHUNK_SIZE..]).to_string();
        let second = scratch.path().join("blobs").join(&name[3..5]).join(&name);
        assert!(second.exists());

        let address = "127.0.0.1:0".parse().expect("an address");
        let gateway = Gateway::bind(address).await.expect("bound");
        let address = gateway.address();
        let readable = Readable {
            root,
            seq: 1,
            record: root,
            withdrawn: 0,
            records: Vec::new(),
        };
        let (_, sites) = watch::channel(Arc::new(BTreeMap::from([(site(), readable)])));
        let mut tasks = JoinSet::new();
        let (_, sealed) = watch::channel(Arc::new(BTreeSet::new()));
        let directory = scratch.path().to_path_buf();
        tasks.spawn(gateway.serve(directory, sites, sealed, None, Logger::new(false)));
        (address, tasks, second)
    }

    /// Sends some bytes and reads until the gateway closes the connection.
    async fn exchange(address: SocketAddr, text: &str) -> String {
        let work = async {
            let mut stream = TcpStream::connect(address).await.expect("connected");
            stream.write_all(text.as_bytes()).await.expect("sent");
            let mut answer = Vec::new();
            stream.read_to_end(&mut answer).await.expect("read");
            String::from_utf8_lossy(&answer).into_owned()
        };
        timeout(Duration::from_secs(20), work)
            .await
            .expect("in time")
    }

    fn get(address: SocketAddr, method: &str, target: &str, more: &str) -> String {
        let port = address.port();
        let site = site();
        format!("{method} {target} HTTP/1.1\r\nHost: {site}.localhost:{port}\r\n{more}\r\n")
    }

    const CLOSE: &str = "Connection: close\r\n";

    #[tokio::test]
    async fn files_are_served_with_their_headers() {
        let scratch = Scratch::new("gateway-files");
        let (address, _tasks, _) = start(&scratch).await;
        let answer = exchange(address, &get(address, "GET", "/", CLOSE)).await;
        let (head, body) = answer.split_once("\r\n\r\n").expect("a head");
        assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{head}");
        assert_eq!(body, "<p>start");
        for line in [
            "Content-Type: text/html",
            "Content-Length: 8",
            "X-Content-Type-Options: nosniff",
            "Content-Security-Policy: default-src 'self'; frame-ancestors 'none'; \
             base-uri 'self'; form-action 'self'",
            "Referrer-Policy: no-referrer",
            "Cross-Origin-Resource-Policy: same-origin",
            "Cache-Control: no-cache",
        ] {
            assert!(head.split("\r\n").any(|found| found == line), "{line}");
        }
        let etag = head
            .split("\r\n")
            .find_map(|line| line.strip_prefix("ETag: "))
            .expect("a tag");
        let more = format!("If-None-Match: {etag}\r\n{CLOSE}");
        let answer = exchange(address, &get(address, "GET", "/", &more)).await;
        assert!(answer.starts_with("HTTP/1.1 304 "), "{answer}");
        assert!(answer.ends_with("\r\n\r\n"), "{answer}");

        let answer = exchange(address, &get(address, "HEAD", "/large.bin", CLOSE)).await;
        let length = format!("Content-Length: {}\r\n", CHUNK_SIZE + 10);
        assert!(answer.contains(&length), "{answer}");
        assert!(answer.ends_with("\r\n\r\n"), "{answer}");
        let answer = exchange(address, &get(address, "GET", "/empty.txt", CLOSE)).await;
        assert!(answer.contains("Content-Length: 0\r\n"), "{answer}");

        let answer = exchange(address, &get(address, "GET", "/sub?a", CLOSE)).await;
        assert!(answer.starts_with("HTTP/1.1 308 "), "{answer}");
        assert!(answer.contains("Location: /sub/?a\r\n"), "{answer}");
        let answer = exchange(address, &get(address, "GET", "/sub/", CLOSE)).await;
        assert!(answer.ends_with("<p>sub"), "{answer}");
    }

    #[tokio::test]
    async fn one_connection_carries_several_requests() {
        let scratch = Scratch::new("gateway-several");
        let (address, _tasks, _) = start(&scratch).await;
        let mut text = get(address, "GET", "/", "");
        text += &get(address, "GET", "/absent", "");
        text += &get(address, "GET", "/sub/", CLOSE);
        text += &get(address, "GET", "/", "");
        let answers = exchange(address, &text).await;
        assert!(!answers.contains("TUR-Name"), "{answers}");
        assert_eq!(answers.matches("HTTP/1.1 200 OK").count(), 2, "{answers}");
        assert_eq!(answers.matches("HTTP/1.1 404 ").count(), 1, "{answers}");
        assert!(answers.ends_with("<p>sub"), "{answers}");
    }

    #[tokio::test]
    async fn without_a_ledger_no_name_shows_anything() {
        let scratch = Scratch::new("gateway-no-ledger");
        let (address, _tasks, _) = start(&scratch).await;
        let port = address.port();
        let text = format!("GET / HTTP/1.1\r\nHost: mycompany.ai.localhost:{port}\r\n{CLOSE}\r\n");
        let answer = exchange(address, &text).await;
        assert!(answer.starts_with("HTTP/1.1 404 "), "{answer}");
    }

    #[tokio::test]
    async fn what_is_refused_ends_the_connection() {
        let scratch = Scratch::new("gateway-refused");
        let (address, _tasks, _) = start(&scratch).await;
        let port = address.port();
        let long = format!("GET /{} HTTP/1.1\r\n", "a".repeat(MAX_HEAD));
        let post = get(address, "POST", "/", "Content-Length: 3\r\n") + "abc";
        let rebound = format!("GET / HTTP/1.1\r\nHost: example.com:{port}\r\n\r\n");
        for (text, status) in [
            ("GET / HTTP/1.1\nHost: x\n\n".to_owned(), "400"),
            ("GET / HTTP/1.1\r\n\r\n".to_owned(), "400"),
            (get(address, "GET", "/%2e%2e/a", ""), "400"),
            (rebound, "421"),
            (long, "431"),
            (post, "405"),
        ] {
            let answer = exchange(address, &text).await;
            let start = format!("HTTP/1.1 {status} ");
            assert!(answer.starts_with(&start), "{status}: {answer}");
            assert!(answer.contains(CLOSE), "{answer}");
            assert!(!answer.contains("<p>"), "{answer}");
            assert_eq!(answer.contains("Allow: GET, HEAD\r\n"), status == "405");
        }
    }

    #[tokio::test]
    async fn a_damaged_file_is_never_sent_as_if_it_were_whole() {
        let scratch = Scratch::new("gateway-damaged");
        let (address, _tasks, second) = start(&scratch).await;
        std::fs::write(&second, b"0123456789").expect("written");
        let request = get(address, "GET", "/large.bin", CLOSE);
        let mut stream = TcpStream::connect(address).await.expect("connected");
        stream.write_all(request.as_bytes()).await.expect("sent");
        let mut answer = Vec::new();
        let read = timeout(Duration::from_secs(20), stream.read_to_end(&mut answer));
        let _ = read.await.expect("in time");
        let end = answer
            .windows(4)
            .position(|bytes| bytes == b"\r\n\r\n")
            .expect("a head");
        // The first chunk is right, and nothing of the second one follows.
        assert_eq!(answer.len() - end - 4, CHUNK_SIZE);

        // Where the first part is damaged, there is time to say so.
        for entry in std::fs::read_dir(scratch.path().join("blobs")).expect("read") {
            let group = entry.expect("read").path();
            for file in std::fs::read_dir(group).expect("read") {
                let file = file.expect("read").path();
                std::fs::write(file, b"nonsense").expect("written");
            }
        }
        let answer = exchange(address, &get(address, "GET", "/", CLOSE)).await;
        assert!(answer.starts_with("HTTP/1.1 500 "), "{answer}");
        assert!(!answer.contains("nonsense"), "{answer}");
    }
}
