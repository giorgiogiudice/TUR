// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The server side of the control socket.
//!
//! It turns lines into calls and hands them to the daemon. Who may use the
//! socket is decided by the file system: the socket is in a directory only its
//! owner can enter, and has the mode 0600 itself.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use tur_network::files::{FILE_MODE, create_private_directory};

use crate::control::{Call, MAX_LINE, Response, parse_request};
use crate::errors::{Failure, ShellCode};

/// How many programs can be connected at the same time.
pub const MAX_CLIENTS: usize = 32;

/// How long a client may take to read a line.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

/// What the daemon answers.
#[derive(Debug)]
pub enum Reply {
    /// The result.
    Result(Value),
    /// An empty result, and from now on these lines.
    Events(mpsc::Receiver<String>),
    /// An empty result. Once it is written, the sender is dropped, and the
    /// daemon can stop.
    Farewell(oneshot::Sender<()>),
}

/// A call on its way to the daemon.
#[derive(Debug)]
pub struct Request {
    /// What is asked for.
    pub call: Call,
    /// Where the answer goes.
    pub reply: oneshot::Sender<Result<Reply, Failure>>,
}

/// The listening control socket. The file is removed on drop.
#[derive(Debug)]
pub struct ControlSocket {
    listener: UnixListener,
    file: SocketFile,
}

/// Removes the socket on drop.
#[derive(Debug)]
struct SocketFile(PathBuf);

impl Drop for SocketFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl ControlSocket {
    /// Creates the socket. `uid` is the user the directory must belong to.
    ///
    /// # Errors
    ///
    /// [`ShellCode::AlreadyRunning`] if a program answers on it, and
    /// [`ShellCode::SocketUnusable`] if others could reach it or it cannot be
    /// created.
    pub fn bind(path: &Path, uid: u32) -> Result<ControlSocket, Failure> {
        let directory = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .ok_or_else(|| unusable(path, "it is not in a directory"))?;
        create_private_directory(directory)?;
        let metadata = fs::metadata(directory).map_err(|error| unusable(path, error))?;
        if metadata.uid() != uid {
            return Err(unusable(path, "its directory belongs to somebody else"));
        }
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(unusable(path, "others can enter its directory"));
        }
        remove_stale(path)?;
        let listener = UnixListener::bind(path).map_err(|error| unusable(path, error))?;
        // From here on the file is removed whatever happens. That others
        // cannot enter the directory covers the moment before the next line.
        let file = SocketFile(path.to_path_buf());
        fs::set_permissions(path, fs::Permissions::from_mode(FILE_MODE))
            .map_err(|error| unusable(path, error))?;
        Ok(ControlSocket { listener, file })
    }

    /// Serves clients until it is cancelled.
    pub async fn serve(self, requests: mpsc::Sender<Request>) {
        let ControlSocket { listener, file } = self;
        // Held until this future is dropped.
        let _file = file;
        let places = Arc::new(Semaphore::new(MAX_CLIENTS));
        let mut clients: JoinSet<()> = JoinSet::new();
        loop {
            while clients.try_join_next().is_some() {}
            let Ok((stream, _)) = listener.accept().await else {
                // Such as too many open files. It may pass.
                sleep(Duration::from_millis(100)).await;
                continue;
            };
            let Ok(place) = Arc::clone(&places).try_acquire_owned() else {
                continue;
            };
            let requests = requests.clone();
            clients.spawn(async move {
                converse(stream, requests).await;
                drop(place);
            });
        }
    }
}

fn unusable(path: &Path, detail: impl std::fmt::Display) -> Failure {
    Failure::new(
        ShellCode::SocketUnusable,
        format!("{}: {detail}", path.display()),
    )
}

/// Removes a socket a daemon left behind, but only if nobody answers on it.
fn remove_stale(path: &Path) -> Result<(), Failure> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(unusable(path, error)),
        Ok(metadata) if !metadata.file_type().is_socket() => {
            return Err(unusable(path, "there is a file that is not a socket"));
        }
        Ok(_) => {}
    }
    match std::os::unix::net::UnixStream::connect(path) {
        Ok(_) => Err(Failure::new(
            ShellCode::AlreadyRunning,
            format!("a program answers on {}", path.display()),
        )),
        Err(error) if error.kind() == ErrorKind::ConnectionRefused => {
            fs::remove_file(path).map_err(|error| unusable(path, error))
        }
        Err(error) => Err(unusable(path, error)),
    }
}

/// Answers the requests of one client.
async fn converse(stream: UnixStream, requests: mpsc::Sender<Request>) {
    let (read, mut write) = stream.into_split();
    let mut reader = BufReader::new(read);
    loop {
        let mut line: Vec<u8> = Vec::new();
        let mut limited = (&mut reader).take(MAX_LINE as u64 + 1);
        match limited.read_until(b'\n', &mut line).await {
            Ok(count) if count > 0 => {}
            _ => return,
        }
        if line.last() != Some(&b'\n') {
            if line.len() > MAX_LINE {
                let failure = Failure::new(ShellCode::RequestInvalid, "the line is too long");
                write_line(&mut write, &answer_line(0, Err(failure))).await;
            }
            // What follows cannot be told apart from the rest of this line.
            return;
        }
        let (id, call) = parse_request(&line);
        let reply = match call {
            Ok(call) => ask(&requests, call).await,
            Err(failure) => Err(failure),
        };
        let written = match reply {
            Ok(Reply::Result(result)) => write_line(&mut write, &answer_line(id, Ok(result))).await,
            Err(failure) => write_line(&mut write, &answer_line(id, Err(failure))).await,
            Ok(Reply::Farewell(done)) => {
                write_line(&mut write, &answer_line(id, Ok(json!({})))).await;
                drop(done);
                false
            }
            Ok(Reply::Events(events)) => {
                if write_line(&mut write, &answer_line(id, Ok(json!({})))).await {
                    publish(&mut reader, &mut write, events).await;
                }
                false
            }
        };
        if !written {
            return;
        }
    }
}

async fn ask(requests: &mpsc::Sender<Request>, call: Call) -> Result<Reply, Failure> {
    let (reply, answer) = oneshot::channel();
    let stopping = || Failure::new(ShellCode::Unavailable, "it is stopping");
    requests
        .send(Request { call, reply })
        .await
        .map_err(|_| stopping())?;
    answer.await.map_err(|_| stopping())?
}

/// Writes events until the daemon or the client ends it. Whatever the client
/// still sends is ignored.
async fn publish(
    reader: &mut BufReader<OwnedReadHalf>,
    write: &mut OwnedWriteHalf,
    mut events: mpsc::Receiver<String>,
) {
    let mut ignored = [0u8; 256];
    loop {
        tokio::select! {
            event = events.recv() => {
                let Some(line) = event else { return };
                if !write_line(write, &line).await {
                    return;
                }
            }
            read = reader.read(&mut ignored) => {
                if !matches!(read, Ok(count) if count > 0) {
                    return;
                }
            }
        }
    }
}

fn answer_line(id: u64, answer: Result<Value, Failure>) -> String {
    let response = Response::new(id, answer);
    let mut line = serde_json::to_string(&response).unwrap_or_default();
    line.push('\n');
    line
}

async fn write_line(write: &mut OwnedWriteHalf, line: &str) -> bool {
    matches!(
        timeout(WRITE_TIMEOUT, write.write_all(line.as_bytes())).await,
        Ok(Ok(()))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::effective_uid;
    use crate::testing::Scratch;

    fn uid() -> u32 {
        effective_uid().expect("known")
    }

    #[tokio::test]
    async fn the_socket_is_private_and_goes_away() {
        let scratch = Scratch::new("socket");
        let path = scratch.path().join("run").join("control.sock");
        let socket = ControlSocket::bind(&path, uid()).expect("bound");
        let mode = |path: &Path| fs::metadata(path).expect("exists").permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(&scratch.path().join("run")), 0o700);

        let failure = ControlSocket::bind(&path, uid()).expect_err("in use");
        assert_eq!(failure.code, ShellCode::AlreadyRunning.as_str());
        drop(socket);
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn a_stale_socket_is_replaced_and_another_file_is_not() {
        let scratch = Scratch::new("stale");
        let path = scratch.path().join("control.sock");
        drop(std::os::unix::net::UnixListener::bind(&path).expect("bound"));
        assert!(path.exists());
        drop(ControlSocket::bind(&path, uid()).expect("bound"));

        fs::write(&path, "precious").expect("written");
        let failure = ControlSocket::bind(&path, uid()).expect_err("a file");
        assert_eq!(failure.code, ShellCode::SocketUnusable.as_str());
        assert_eq!(fs::read_to_string(&path).expect("kept"), "precious");
    }

    #[tokio::test]
    async fn a_directory_others_can_enter_is_refused() {
        let scratch = Scratch::new("open");
        let directory = scratch.path().join("run");
        fs::create_dir(&directory).expect("created");
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o755)).expect("changed");
        let failure =
            ControlSocket::bind(&directory.join("control.sock"), uid()).expect_err("refused");
        assert_eq!(failure.code, ShellCode::SocketUnusable.as_str());
    }
}
