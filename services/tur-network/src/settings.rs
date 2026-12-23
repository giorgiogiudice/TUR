// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The settings of TUR Network.
//!
//! The rule the defaults encode: **nothing listens, announces itself or
//! contacts any other machine until the person switches participation on, and
//! no relay or bootstrap server is built in.** The list of relays is empty
//! until the person puts one in it.
//!
//! In the same way a node **stores nothing for others** until the person
//! switches hosting on, sets both limits above zero, and gives another node
//! the ability `blob-store`. What is in a **sealed** site nobody can see on
//! the computer that hosts it, so [`Settings::hosting_sealed`] says for whom it
//! does that. And a node holds **no read key** of a site of somebody else until
//! [`Settings::sealed_keys`] is switched on.
//!
//! What a trusted node of another person may ask of this one is limited from
//! the start ([`crate::budget`]). The limits can be changed and not removed.

use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};

use crate::SCHEMA_VERSION;
use crate::codes::{NetworkCode, NetworkError};
use crate::files::{from_document, read_optional, to_document, write_atomic};
use crate::record::{MAX_HINTS, is_relay_url};

/// The name of the settings file in the state directory.
pub const SETTINGS_FILE: &str = "settings.json";

/// The largest value of [`Settings::max_peers`].
pub const MAX_PEERS_LIMIT: u32 = 1024;

const DEFAULT_MAX_PEERS: u32 = 64;
const DEFAULT_PEER_MESSAGES: u32 = 120;
const DEFAULT_PEER_STREAMS: u32 = 4;
const DEFAULT_PEER_BLOB_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const DEFAULT_PEER_QUESTIONS: u32 = 1200;

/// The names of the settings, as [`Settings::set`] takes them.
pub const SETTING_NAMES: [&str; 14] = [
    "enabled",
    "listen",
    "lan_discovery",
    "relays",
    "max_peers",
    "hosting_enabled",
    "hosting_quota_bytes",
    "hosting_quota_per_peer_bytes",
    "peer_messages_per_minute",
    "peer_streams_per_protocol",
    "peer_blob_bytes_per_hour",
    "peer_site_questions_per_minute",
    "sealed_keys",
    "hosting_sealed",
];

string_enum! {
    /// For whom sealed sites are hosted, of the nodes that may have sites
    /// hosted here at all.
    pub enum HostingSealed {
        /// For nobody.
        Nobody => "nobody",
        /// For the other nodes of the same person.
        OwnNodes => "own-nodes",
        /// For every node with the ability `blob-store`.
        EveryoneAllowed => "everyone-allowed",
    }
}

impl<'de> Deserialize<'de> for HostingSealed {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<HostingSealed, D::Error> {
        let text = String::deserialize(deserializer)?;
        HostingSealed::from_text(&text)
            .ok_or_else(|| serde::de::Error::custom("not a value of hosting_sealed"))
    }
}

/// The settings. A property that is absent from the file has its default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// The version of the document, 1.
    pub schema_version: u32,
    /// Whether this computer takes part at all. Off by default. While it is
    /// off, every other setting is without effect.
    #[serde(default)]
    pub enabled: bool,
    /// Whether other nodes can connect to this one. Off by default: the node
    /// then only makes connections itself.
    #[serde(default)]
    pub listen: bool,
    /// Whether this node announces itself on the local network and looks for
    /// its peers there. Off by default.
    #[serde(default)]
    pub lan_discovery: bool,
    /// The relays to use. Empty by default: none is built in.
    #[serde(default)]
    pub relays: Vec<String>,
    /// How many nodes can be trusted at the same time.
    #[serde(default = "default_max_peers")]
    pub max_peers: u32,
    /// Whether sites are kept here for other nodes. Off by default.
    #[serde(default)]
    pub hosting_enabled: bool,
    /// How many bytes all other nodes together may have kept here. Zero by
    /// default.
    #[serde(default)]
    pub hosting_quota_bytes: u64,
    /// How many bytes one other node may have kept here. Zero by default.
    #[serde(default)]
    pub hosting_quota_per_peer_bytes: u64,
    /// How many messages one node of another person may send in a minute.
    #[serde(default = "default_peer_messages")]
    pub peer_messages_per_minute: u32,
    /// How many streams of one protocol such a node may have open at once.
    #[serde(default = "default_peer_streams")]
    pub peer_streams_per_protocol: u32,
    /// How many bytes of blobs such a node may fetch from here in an hour. No
    /// blob larger than this is ever served; the largest there are have
    /// [`crate::content::MAX_BLOB`] bytes.
    #[serde(default = "default_peer_blob_bytes")]
    pub peer_blob_bytes_per_hour: u64,
    /// How many requests about sites and hosting such a node may make in a
    /// minute. A publisher audits a host at most once a second, with
    /// [`crate::hosting::AUDIT_BLOBS`] requests, so with less than 480 one
    /// that has many sites here may fail to finish its audits.
    #[serde(default = "default_peer_questions")]
    pub peer_site_questions_per_minute: u32,
    /// Whether this node asks for the read keys of sealed sites and keeps them.
    /// Off by default: it can then host and fetch sealed sites, and read none
    /// but its own.
    #[serde(default)]
    pub sealed_keys: bool,
    /// For whom sealed sites are hosted, once hosting is switched on.
    #[serde(default = "default_hosting_sealed")]
    pub hosting_sealed: HostingSealed,
}

fn default_max_peers() -> u32 {
    DEFAULT_MAX_PEERS
}

fn default_peer_messages() -> u32 {
    DEFAULT_PEER_MESSAGES
}

fn default_peer_streams() -> u32 {
    DEFAULT_PEER_STREAMS
}

fn default_peer_blob_bytes() -> u64 {
    DEFAULT_PEER_BLOB_BYTES
}

fn default_peer_questions() -> u32 {
    DEFAULT_PEER_QUESTIONS
}

fn default_hosting_sealed() -> HostingSealed {
    HostingSealed::OwnNodes
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            schema_version: SCHEMA_VERSION,
            enabled: false,
            listen: false,
            lan_discovery: false,
            relays: Vec::new(),
            max_peers: DEFAULT_MAX_PEERS,
            hosting_enabled: false,
            hosting_quota_bytes: 0,
            hosting_quota_per_peer_bytes: 0,
            peer_messages_per_minute: DEFAULT_PEER_MESSAGES,
            peer_streams_per_protocol: DEFAULT_PEER_STREAMS,
            peer_blob_bytes_per_hour: DEFAULT_PEER_BLOB_BYTES,
            peer_site_questions_per_minute: DEFAULT_PEER_QUESTIONS,
            sealed_keys: false,
            hosting_sealed: HostingSealed::OwnNodes,
        }
    }
}

impl Settings {
    /// Changes one setting by its name.
    ///
    /// Switches take `true` or `false`; `relays` takes addresses separated by
    /// commas, or an empty text for none; `hosting_sealed` takes `nobody`,
    /// `own-nodes` or `everyone-allowed`; the others take a number.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SettingInvalid`]; nothing is changed then.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), NetworkError> {
        let mut changed = self.clone();
        match name {
            "enabled" => changed.enabled = switch(name, value)?,
            "listen" => changed.listen = switch(name, value)?,
            "lan_discovery" => changed.lan_discovery = switch(name, value)?,
            "relays" => {
                changed.relays = value
                    .split(',')
                    .map(str::trim)
                    .filter(|relay| !relay.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            "max_peers" => changed.max_peers = number(name, value)?,
            "hosting_enabled" => changed.hosting_enabled = switch(name, value)?,
            "hosting_quota_bytes" => changed.hosting_quota_bytes = bytes(name, value)?,
            "hosting_quota_per_peer_bytes" => {
                changed.hosting_quota_per_peer_bytes = bytes(name, value)?;
            }
            "peer_messages_per_minute" => {
                changed.peer_messages_per_minute = number(name, value)?;
            }
            "peer_streams_per_protocol" => {
                changed.peer_streams_per_protocol = number(name, value)?;
            }
            "peer_blob_bytes_per_hour" => {
                changed.peer_blob_bytes_per_hour = bytes(name, value)?;
            }
            "peer_site_questions_per_minute" => {
                changed.peer_site_questions_per_minute = number(name, value)?;
            }
            "sealed_keys" => changed.sealed_keys = switch(name, value)?,
            "hosting_sealed" => {
                changed.hosting_sealed = HostingSealed::from_text(value).ok_or_else(|| {
                    invalid("hosting_sealed takes nobody, own-nodes or everyone-allowed")
                })?;
            }
            _ => {
                return Err(invalid(&format!(
                    "there is no such setting; the settings are {}",
                    SETTING_NAMES.join(", ")
                )));
            }
        }
        changed.validate()?;
        *self = changed;
        Ok(())
    }

    /// Checks the values.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::SettingInvalid`].
    pub fn validate(&self) -> Result<(), NetworkError> {
        if self.max_peers == 0 || self.max_peers > MAX_PEERS_LIMIT {
            return Err(invalid(&format!(
                "max_peers is between 1 and {MAX_PEERS_LIMIT}"
            )));
        }
        if self.relays.len() > MAX_HINTS {
            return Err(invalid(&format!("there are at most {MAX_HINTS} relays")));
        }
        if !self.relays.iter().all(|relay| is_relay_url(relay)) {
            return Err(invalid("the address of a relay is not usable"));
        }
        // Without a limit of at least one a trusted node could do nothing, and
        // that is what its abilities are for.
        if self.peer_messages_per_minute == 0
            || self.peer_streams_per_protocol == 0
            || self.peer_blob_bytes_per_hour == 0
            || self.peer_site_questions_per_minute == 0
        {
            return Err(invalid("the limits for other nodes are at least 1"));
        }
        Ok(())
    }

    /// The JSON document of the settings.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no settings cause.
    pub fn to_json(&self) -> Result<String, NetworkError> {
        to_document(self)
    }

    /// Reads the document of [`Settings::to_json`].
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`] for another form or version,
    /// [`NetworkCode::SettingInvalid`] for a value out of its range.
    pub fn from_json(text: &str) -> Result<Settings, NetworkError> {
        let settings: Settings = from_document(text)?;
        if settings.schema_version != SCHEMA_VERSION {
            return Err(NetworkError::new(
                NetworkCode::StateInvalid,
                format!("settings version {} is not known", settings.schema_version),
            ));
        }
        settings.validate()?;
        Ok(settings)
    }

    /// Reads the settings from their file. No file means the defaults.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnreadable`], and those of
    /// [`Settings::from_json`].
    pub fn load(path: &Path) -> Result<Settings, NetworkError> {
        match read_optional(path)? {
            Some(text) => Settings::from_json(&text),
            None => Ok(Settings::default()),
        }
    }

    /// Replaces the settings file.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateUnwritable`].
    pub fn save(&self, path: &Path) -> Result<(), NetworkError> {
        write_atomic(path, &self.to_json()?)
    }
}

fn switch(name: &str, value: &str) -> Result<bool, NetworkError> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(invalid(&format!("{name} takes true or false"))),
    }
}

fn number(name: &str, value: &str) -> Result<u32, NetworkError> {
    value
        .parse::<u32>()
        .map_err(|_| invalid(&format!("{name} takes a number")))
}

fn bytes(name: &str, value: &str) -> Result<u64, NetworkError> {
    value
        .parse::<u64>()
        .map_err(|_| invalid(&format!("{name} takes a number of bytes")))
}

fn invalid(detail: &str) -> NetworkError {
    NetworkError::new(NetworkCode::SettingInvalid, detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Scratch;

    #[test]
    fn everything_starts_switched_off() {
        let settings = Settings::default();
        assert!(!settings.enabled);
        assert!(!settings.listen);
        assert!(!settings.lan_discovery);
        assert!(settings.relays.is_empty());
        assert_eq!(settings.max_peers, 64);
        assert!(!settings.hosting_enabled);
        assert_eq!(settings.hosting_quota_bytes, 0);
        assert_eq!(settings.hosting_quota_per_peer_bytes, 0);
        assert!(!settings.sealed_keys);
        assert_eq!(settings.hosting_sealed, HostingSealed::OwnNodes);
        assert_eq!(settings.validate(), Ok(()));
        // And the same for a file that says nothing.
        let read = Settings::from_json("{\"schema_version\":1}");
        assert_eq!(read, Ok(settings));
    }

    #[test]
    fn settings_are_changed_by_name() {
        let mut settings = Settings::default();
        settings.set("enabled", "true").expect("set");
        settings.set("listen", "true").expect("set");
        settings.set("lan_discovery", "true").expect("set");
        settings
            .set("relays", "https://a.example, https://b.example")
            .expect("set");
        settings.set("max_peers", "3").expect("set");
        settings.set("hosting_enabled", "true").expect("set");
        settings.set("hosting_quota_bytes", "2000").expect("set");
        settings
            .set("hosting_quota_per_peer_bytes", "1000")
            .expect("set");
        for (name, value) in [
            ("peer_messages_per_minute", "4"),
            ("peer_streams_per_protocol", "5"),
            ("peer_blob_bytes_per_hour", "6"),
            ("peer_site_questions_per_minute", "7"),
            ("sealed_keys", "true"),
            ("hosting_sealed", "everyone-allowed"),
        ] {
            settings.set(name, value).expect("set");
        }
        let expected = Settings {
            schema_version: 1,
            enabled: true,
            listen: true,
            lan_discovery: true,
            relays: vec![
                "https://a.example".to_owned(),
                "https://b.example".to_owned(),
            ],
            max_peers: 3,
            hosting_enabled: true,
            hosting_quota_bytes: 2000,
            hosting_quota_per_peer_bytes: 1000,
            peer_messages_per_minute: 4,
            peer_streams_per_protocol: 5,
            peer_blob_bytes_per_hour: 6,
            peer_site_questions_per_minute: 7,
            sealed_keys: true,
            hosting_sealed: HostingSealed::EveryoneAllowed,
        };
        assert_eq!(settings, expected);
        settings.set("relays", "").expect("set");
        assert!(settings.relays.is_empty());
        for name in SETTING_NAMES {
            assert!(settings.set(name, "no such value").is_err(), "{name}");
        }
    }

    #[test]
    fn a_file_from_before_there_was_hosting_is_read() {
        let text = "{\"schema_version\":1,\"enabled\":true,\"listen\":true,\
                    \"lan_discovery\":false,\"relays\":[\"https://a.example\"],\"max_peers\":7}";
        let expected = Settings {
            enabled: true,
            listen: true,
            relays: vec!["https://a.example".to_owned()],
            max_peers: 7,
            ..Settings::default()
        };
        assert_eq!(Settings::from_json(text), Ok(expected));
    }

    #[test]
    fn a_wrong_value_changes_nothing() {
        let mut settings = Settings::default();
        for (name, value) in [
            ("enabled", "yes"),
            ("max_peers", "0"),
            ("max_peers", "1025"),
            ("max_peers", "-1"),
            ("relays", "relay"),
            ("hosting_quota_bytes", "10 GB"),
            ("hosting_quota_per_peer_bytes", "-1"),
            ("peer_messages_per_minute", "0"),
            ("peer_streams_per_protocol", "0"),
            ("peer_blob_bytes_per_hour", "0"),
            ("peer_site_questions_per_minute", "0"),
            ("sealed_keys", "yes"),
            ("hosting_sealed", "everyone"),
            ("other", "true"),
        ] {
            let error = settings.set(name, value).expect_err("refused");
            assert_eq!(error.code, NetworkCode::SettingInvalid, "{name}");
        }
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn the_file_reads_back_and_is_strict() {
        let scratch = Scratch::new("settings");
        let path = scratch.path().join(SETTINGS_FILE);
        assert_eq!(Settings::load(&path), Ok(Settings::default()));
        let settings = Settings {
            enabled: true,
            ..Settings::default()
        };
        settings.save(&path).expect("saved");
        assert_eq!(Settings::load(&path), Ok(settings));
        for wrong in [
            "{}",
            "{\"schema_version\":2}",
            "{\"schema_version\":1,\"more\":true}",
            "{\"schema_version\":1,\"enabled\":\"true\"}",
        ] {
            let error = Settings::from_json(wrong).expect_err("refused");
            assert_eq!(error.code, NetworkCode::StateInvalid, "{wrong}");
        }
        let error = Settings::from_json("{\"schema_version\":1,\"max_peers\":0}");
        let error = error.expect_err("refused");
        assert_eq!(error.code, NetworkCode::SettingInvalid);
    }
}
