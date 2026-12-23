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
//! the ability `blob-store`.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::SCHEMA_VERSION;
use crate::codes::{NetworkCode, NetworkError};
use crate::files::{from_document, read_optional, to_document, write_atomic};
use crate::record::{MAX_HINTS, is_relay_url};

/// The name of the settings file in the state directory.
pub const SETTINGS_FILE: &str = "settings.json";

/// The largest value of [`Settings::max_peers`].
pub const MAX_PEERS_LIMIT: u32 = 1024;

const DEFAULT_MAX_PEERS: u32 = 64;

/// The names of the settings, as [`Settings::set`] takes them.
pub const SETTING_NAMES: [&str; 8] = [
    "enabled",
    "listen",
    "lan_discovery",
    "relays",
    "max_peers",
    "hosting_enabled",
    "hosting_quota_bytes",
    "hosting_quota_per_peer_bytes",
];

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
}

fn default_max_peers() -> u32 {
    DEFAULT_MAX_PEERS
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
        }
    }
}

impl Settings {
    /// Changes one setting by its name.
    ///
    /// Switches take `true` or `false`; `relays` takes addresses separated by
    /// commas, or an empty text for none; the others take a number.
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
            "max_peers" => {
                changed.max_peers = value
                    .parse::<u32>()
                    .map_err(|_| invalid("max_peers takes a number"))?;
            }
            "hosting_enabled" => changed.hosting_enabled = switch(name, value)?,
            "hosting_quota_bytes" => changed.hosting_quota_bytes = bytes(name, value)?,
            "hosting_quota_per_peer_bytes" => {
                changed.hosting_quota_per_peer_bytes = bytes(name, value)?;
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
