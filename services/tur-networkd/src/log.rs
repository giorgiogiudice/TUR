// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The log: one JSON object for each line, on the standard error output.
//!
//! What may be in a log line is decided by the type [`Field`], not by care at
//! every call: there is no kind of field for a secret or for the text of a
//! message, and a node is written as its fingerprint unless the person asked
//! for whole identifiers.

use std::io::Write;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};
use tur_network::NodeId;

/// The longest text in a field, in characters.
const MAX_TEXT: usize = 200;

/// How serious a log line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Something normal.
    Info,
    /// Something was refused or lost.
    Warning,
    /// Something needs attention.
    Error,
}

impl Level {
    /// The word in the log line.
    pub const fn as_str(self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Error => "error",
        }
    }
}

/// The value of a field of a log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field<'a> {
    /// A node, written as its fingerprint unless whole identifiers were asked
    /// for.
    Node(NodeId),
    /// A code, a fixed word or the text of an error of the transport. Never
    /// anything a person wrote.
    Text(&'a str),
    /// A number.
    Number(u64),
    /// Yes or no.
    Flag(bool),
}

/// Writes the log.
#[derive(Debug, Clone, Copy)]
pub struct Logger {
    verbose_ids: bool,
    /// Where only a test has every line written as well.
    copy: Option<&'static Mutex<String>>,
}

impl Logger {
    /// A logger. With `verbose_ids` it writes whole node identifiers.
    pub fn new(verbose_ids: bool) -> Logger {
        Logger {
            verbose_ids,
            copy: None,
        }
    }

    /// The same logger, which also adds every line to this text. Only tests
    /// have one ([`crate::config::Testing`]).
    #[doc(hidden)]
    pub fn with_copy(self, copy: Option<&'static Mutex<String>>) -> Logger {
        Logger { copy, ..self }
    }

    /// Writes one line. A log that cannot be written is not a reason to stop.
    pub fn write(&self, level: Level, event: &str, fields: &[(&str, Field<'_>)]) {
        let line = self.render(now_ms(), level, event, fields);
        let _ = writeln!(std::io::stderr().lock(), "{line}");
        if let Some(copy) = self.copy {
            let mut copy = copy.lock().unwrap_or_else(PoisonError::into_inner);
            copy.push_str(&line);
            copy.push('\n');
        }
    }

    /// The text of one line, without the line end.
    pub fn render(
        &self,
        time_ms: u64,
        level: Level,
        event: &str,
        fields: &[(&str, Field<'_>)],
    ) -> String {
        let mut line: Map<String, Value> = Map::new();
        for (name, field) in fields {
            let value = match field {
                Field::Node(node) if self.verbose_ids => Value::from(node.to_string()),
                Field::Node(node) => Value::from(node.fingerprint()),
                Field::Text(text) => Value::from(text.chars().take(MAX_TEXT).collect::<String>()),
                Field::Number(number) => Value::from(*number),
                Field::Flag(flag) => Value::from(*flag),
            };
            line.insert((*name).to_owned(), value);
        }
        // Last, so that no field can take their place.
        line.insert("time_ms".to_owned(), Value::from(time_ms));
        line.insert("level".to_owned(), Value::from(level.as_str()));
        line.insert("event".to_owned(), Value::from(event));
        Value::Object(line).to_string()
    }
}

/// The time in Unix milliseconds. A clock before 1970 counts as 1970.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

/// A time in Unix milliseconds as people read it, such as
/// `2026-12-31 23:59:59 UTC`.
pub fn utc(time_ms: u64) -> String {
    let seconds = time_ms / 1_000;
    let (days, second) = (seconds / 86_400, seconds % 86_400);
    // Counted from 1 March of the year 0, so that a leap day is the last day
    // of its year. 146097 days are 400 years.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = era * 400 + year + u64::from(month <= 2);
    let (hour, minute) = (second / 3_600, second / 60 % 60);
    let second = second % 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_is_a_fingerprint_unless_asked_otherwise() {
        let node = NodeId::from_bytes([7; 32]);
        let fields = [("peer", Field::Node(node))];
        let short = Logger::new(false).render(1, Level::Info, "connected", &fields);
        assert!(short.contains(&node.fingerprint()), "{short}");
        assert!(!short.contains(&node.to_string()), "{short}");
        let long = Logger::new(true).render(1, Level::Info, "connected", &fields);
        assert!(long.contains(&node.to_string()), "{long}");
    }

    #[test]
    fn a_line_is_one_json_object_whatever_the_text() {
        let text = format!("one\ntwo \"three\" {}", "x".repeat(1000));
        let fields = [
            ("reason", Field::Text(&text)),
            ("count", Field::Number(3)),
            ("direct", Field::Flag(true)),
            ("event", Field::Text("another")),
        ];
        let line = Logger::new(false).render(5, Level::Warning, "lost", &fields);
        assert!(!line.contains('\n'));
        let value: Value = serde_json::from_str(&line).expect("JSON");
        assert_eq!(value["event"], "lost");
        assert_eq!(value["level"], "warning");
        assert_eq!(value["time_ms"], 5);
        assert_eq!(value["count"], 3);
        assert_eq!(value["direct"], true);
        let reason = value["reason"].as_str().expect("a text");
        assert_eq!(reason.chars().count(), MAX_TEXT);
    }
}
