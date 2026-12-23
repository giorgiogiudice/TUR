// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The messages that arrived, in `mailbox.jsonl` in the state directory.
//!
//! One message for each line, in the order of their arrival. The file holds
//! at most [`MAX_MESSAGES`]; when it is full, the oldest tenth is dropped at
//! once, so that not every further message writes the whole file anew. Only
//! the identifiers of the messages are held in memory.

use std::collections::{HashSet, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use tur_network::files::{FILE_MODE, write_atomic};
use tur_network::message::Message;
use tur_network::{NetworkCode, NetworkError, NodeId};

/// The name of the file.
pub const MAILBOX_FILE: &str = "mailbox.jsonl";

/// How many messages the file holds at most.
pub const MAX_MESSAGES: usize = 10_000;

/// A message is known by its sender and its identifier.
type Key = (NodeId, String);

/// The messages that arrived.
#[derive(Debug)]
pub struct Mailbox {
    path: PathBuf,
    limit: usize,
    order: VecDeque<Key>,
    known: HashSet<Key>,
    dropped: u64,
}

impl Mailbox {
    /// Opens the mailbox in a directory. Lines that are not messages, such as
    /// one that was cut off when the power failed, are removed.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`] and [`NetworkCode::StateUnwritable`].
    pub fn open(directory: &Path) -> Result<Mailbox, NetworkError> {
        Mailbox::with_limit(directory, MAX_MESSAGES)
    }

    fn with_limit(directory: &Path, limit: usize) -> Result<Mailbox, NetworkError> {
        let mut mailbox = Mailbox {
            path: directory.join(MAILBOX_FILE),
            limit,
            order: VecDeque::new(),
            known: HashSet::new(),
            dropped: 0,
        };
        let mut damaged = false;
        let mut keys: Vec<Key> = Vec::new();
        mailbox.for_each(|line| {
            match parse(line) {
                Some(message) => keys.push(key(&message)),
                None => damaged = true,
            }
            true
        })?;
        for key in keys {
            mailbox.known.insert(key.clone());
            mailbox.order.push_back(key);
        }
        if damaged {
            mailbox.keep_from(0)?;
        }
        Ok(mailbox)
    }

    /// How many messages there are.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Whether there is no message.
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// How many messages were dropped because the mailbox was full, since the
    /// daemon was started.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Adds a message. `false` if it is there already.
    ///
    /// The core remembers what it delivered, but it can only write that down
    /// after the delivery; if the power fails between the two, it delivers the
    /// message again.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnwritable`].
    pub fn append(&mut self, message: &Message) -> Result<bool, NetworkError> {
        let key = key(message);
        if self.known.contains(&key) {
            return Ok(false);
        }
        if self.order.len() >= self.limit {
            let drop = (self.limit / 10).max(1);
            self.keep_from(drop)?;
            self.dropped = self.dropped.saturating_add(drop as u64);
        }
        let mut line = serde_json::to_string(message).map_err(|error| {
            NetworkError::new(
                NetworkCode::StateUnwritable,
                format!("cannot write a message: {error}"),
            )
        })?;
        line.push('\n');
        if let Err(error) = append_synced(&self.path, line.as_bytes()) {
            // Part of the line may be there.
            let _ = self.keep_from(0);
            return Err(unwritable(&self.path, &error));
        }
        self.known.insert(key.clone());
        self.order.push_back(key);
        Ok(true)
    }

    /// The oldest messages, at most `limit`.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`].
    pub fn read(&self, limit: usize) -> Result<Vec<Message>, NetworkError> {
        let mut messages: Vec<Message> = Vec::new();
        if limit == 0 {
            return Ok(messages);
        }
        self.for_each(|line| {
            messages.extend(parse(line));
            messages.len() < limit
        })?;
        Ok(messages)
    }

    /// Removes the oldest `count` messages.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`] and [`NetworkCode::StateUnwritable`];
    /// the messages are then still there.
    pub fn remove_oldest(&mut self, count: usize) -> Result<(), NetworkError> {
        if count == 0 {
            return Ok(());
        }
        self.keep_from(count)
    }

    /// Writes the file anew without the oldest `count` messages and without
    /// lines that are no messages.
    fn keep_from(&mut self, count: usize) -> Result<(), NetworkError> {
        let mut text = String::new();
        let mut seen = 0usize;
        self.for_each(|line| {
            if parse(line).is_some() {
                if seen >= count {
                    text.push_str(line);
                    text.push('\n');
                }
                seen += 1;
            }
            true
        })?;
        write_atomic(&self.path, &text)?;
        for key in self.order.drain(..count.min(self.order.len())) {
            self.known.remove(&key);
        }
        Ok(())
    }

    /// Calls `each` with every line, until it returns `false`. A line that is
    /// not text is given as an empty one.
    fn for_each(&self, mut each: impl FnMut(&str) -> bool) -> Result<(), NetworkError> {
        let file = match fs::File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(unreadable(&self.path, &error)),
        };
        for line in BufReader::new(file).split(b'\n') {
            let line = line.map_err(|error| unreadable(&self.path, &error))?;
            if !each(std::str::from_utf8(&line).unwrap_or_default()) {
                break;
            }
        }
        Ok(())
    }
}

fn key(message: &Message) -> Key {
    (message.from, message.id.clone())
}

fn parse(line: &str) -> Option<Message> {
    serde_json::from_str::<Message>(line).ok()
}

fn append_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(FILE_MODE)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_data()
}

fn unreadable(path: &Path, error: &io::Error) -> NetworkError {
    NetworkError::new(
        NetworkCode::StateUnreadable,
        format!("cannot read {}: {error}", path.display()),
    )
}

fn unwritable(path: &Path, error: &io::Error) -> NetworkError {
    NetworkError::new(
        NetworkCode::StateUnwritable,
        format!("cannot write {}: {error}", path.display()),
    )
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::testing::Scratch;

    fn message(number: usize) -> Message {
        Message {
            id: format!("{number:032x}"),
            from: NodeId::from_bytes([1; 32]),
            to: NodeId::from_bytes([2; 32]),
            sent_at: 5,
            body: format!("message\n{number}"),
        }
    }

    fn numbers(mailbox: &Mailbox) -> Vec<Message> {
        mailbox.read(usize::MAX).expect("readable")
    }

    #[test]
    fn messages_stay_in_order_and_come_once() {
        let scratch = Scratch::new("order");
        let mut mailbox = Mailbox::open(scratch.path()).expect("opens");
        assert!(mailbox.is_empty());
        assert!(numbers(&mailbox).is_empty());
        for number in 0..3 {
            assert_eq!(mailbox.append(&message(number)), Ok(true));
        }
        assert_eq!(mailbox.append(&message(1)), Ok(false));
        let all = vec![message(0), message(1), message(2)];
        assert_eq!(numbers(&mailbox), all);
        assert_eq!(mailbox.read(2).expect("readable"), all[..2]);

        let mut again = Mailbox::open(scratch.path()).expect("opens");
        assert_eq!(again.len(), 3);
        assert_eq!(again.append(&message(2)), Ok(false));
        again.remove_oldest(2).expect("writable");
        assert_eq!(numbers(&again), all[2..]);
        assert_eq!(again.len(), 1);
    }

    #[test]
    fn only_the_owner_can_read_it() {
        let scratch = Scratch::new("mode");
        let mut mailbox = Mailbox::open(scratch.path()).expect("opens");
        mailbox.append(&message(0)).expect("writable");
        let path = scratch.path().join(MAILBOX_FILE);
        let mode = fs::metadata(&path).expect("exists").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_full_mailbox_drops_the_oldest() {
        let scratch = Scratch::new("full");
        let mut mailbox = Mailbox::with_limit(scratch.path(), 10).expect("opens");
        for number in 0..12 {
            mailbox.append(&message(number)).expect("writable");
        }
        assert_eq!(mailbox.len(), 10);
        assert_eq!(mailbox.dropped(), 2);
        assert_eq!(numbers(&mailbox).first(), Some(&message(2)));
        assert_eq!(numbers(&mailbox).last(), Some(&message(11)));
    }

    #[test]
    fn a_line_that_was_cut_off_is_removed() {
        let scratch = Scratch::new("cut");
        let mut mailbox = Mailbox::open(scratch.path()).expect("opens");
        mailbox.append(&message(0)).expect("writable");
        append_synced(&scratch.path().join(MAILBOX_FILE), b"{\"id\":\"00").expect("writable");
        let mut again = Mailbox::open(scratch.path()).expect("opens");
        assert_eq!(again.len(), 1);
        again.append(&message(1)).expect("writable");
        assert_eq!(numbers(&again), vec![message(0), message(1)]);
    }
}
