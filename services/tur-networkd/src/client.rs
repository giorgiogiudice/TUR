// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The client side of the control socket: plain blocking calls.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::control::{Call, EventLine, Response, request_line};
use crate::errors::{Failure, ShellCode};

/// How long to wait for an answer. Switching off waits for connections to
/// close, which takes some seconds at most.
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(60);

/// A connection to the daemon.
#[derive(Debug)]
pub struct Client {
    reader: BufReader<UnixStream>,
    next: u64,
}

impl Client {
    /// Connects to the control socket.
    ///
    /// # Errors
    ///
    /// [`ShellCode::Unavailable`] if no daemon answers there.
    pub fn connect(path: &Path) -> Result<Client, Failure> {
        let stream = UnixStream::connect(path)
            .and_then(|stream| {
                stream.set_read_timeout(Some(ANSWER_TIMEOUT))?;
                stream.set_write_timeout(Some(ANSWER_TIMEOUT))?;
                Ok(stream)
            })
            .map_err(|error| {
                Failure::new(
                    ShellCode::Unavailable,
                    format!("{}: {error}", path.display()),
                )
            })?;
        Ok(Client {
            reader: BufReader::new(stream),
            next: 1,
        })
    }

    /// Asks for something and waits for the result.
    ///
    /// # Errors
    ///
    /// The failure the daemon answers with, or [`ShellCode::Unavailable`] if it
    /// goes away.
    pub fn call(&mut self, call: &Call) -> Result<Value, Failure> {
        let id = self.next;
        self.next += 1;
        let line = request_line(id, call)?;
        self.reader
            .get_mut()
            .write_all(line.as_bytes())
            .map_err(|error| gone(&error))?;
        let answer = self
            .read_line()?
            .ok_or_else(|| Failure::new(ShellCode::Unavailable, "it closed the connection"))?;
        let response: Response = parse(&answer)?;
        if response.id != id {
            return Err(Failure::new(
                ShellCode::Internal,
                "the answer belongs to another request",
            ));
        }
        response.into_result()
    }

    /// After `subscribe`, the next event, however long it takes. `None` when
    /// the daemon ended the connection.
    ///
    /// # Errors
    ///
    /// [`ShellCode::Unavailable`] and [`ShellCode::Internal`].
    pub fn next_event(&mut self) -> Result<Option<EventLine>, Failure> {
        self.reader
            .get_ref()
            .set_read_timeout(None)
            .map_err(|error| gone(&error))?;
        match self.read_line()? {
            Some(line) => Ok(Some(parse(&line)?)),
            None => Ok(None),
        }
    }

    fn read_line(&mut self) -> Result<Option<String>, Failure> {
        let mut line = String::new();
        let count = self
            .reader
            .read_line(&mut line)
            .map_err(|error| gone(&error))?;
        Ok((count > 0).then_some(line))
    }
}

fn gone(error: &std::io::Error) -> Failure {
    Failure::new(ShellCode::Unavailable, error)
}

fn parse<T: serde::de::DeserializeOwned>(line: &str) -> Result<T, Failure> {
    serde_json::from_str(line).map_err(|error| {
        Failure::new(
            ShellCode::Internal,
            format!("the answer cannot be read: {error}"),
        )
    })
}
