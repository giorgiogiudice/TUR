// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Checks a written trust list against `schemas/network-trust.schema.json`.
//!
//! The check is by hand and covers what can drift apart: the names of the
//! properties, which of them are required, the fixed values and the two lists
//! of words. A keyword of the schema that this test does not know fails it,
//! so that the schema cannot grow a rule that is silently skipped.

use std::collections::BTreeSet;

use serde_json::Value;
use tur_network::identity::NodeSecret;
use tur_network::record::Ability;
use tur_network::trust::{Role, TrustEntry, TrustStore};

const SCHEMA: &str = include_str!("../../../schemas/network-trust.schema.json");

const KNOWN_KEYWORDS: &[&str] = &[
    "$schema",
    "$id",
    "$comment",
    "$defs",
    "$ref",
    "title",
    "description",
    "type",
    "additionalProperties",
    "required",
    "properties",
    "items",
    "const",
    "enum",
    "pattern",
    "maxLength",
    "minimum",
];

fn schema() -> Value {
    serde_json::from_str(SCHEMA).expect("the schema is valid JSON")
}

fn written() -> Value {
    let mut store = TrustStore::default();
    for (number, role) in [(1u8, Role::OwnNode), (2u8, Role::Peer)] {
        let entry = TrustEntry {
            node: NodeSecret::from_seed([number; 32]).node_id(),
            label: format!("node {number}"),
            role,
            abilities: Ability::all().to_vec(),
            added_at: 1_800_000_000,
            revoked_at: None,
            domain: Some("home".to_owned()),
        };
        store.add(entry).expect("added");
    }
    let revoked = NodeSecret::from_seed([2; 32]).node_id();
    store.revoke(&revoked, 1_800_000_001).expect("revoked");
    let text = store.to_json().expect("written");
    serde_json::from_str(&text).expect("the list is valid JSON")
}

fn names(object: &Value) -> BTreeSet<String> {
    object
        .as_object()
        .expect("an object")
        .keys()
        .cloned()
        .collect()
}

fn words(list: &Value) -> BTreeSet<String> {
    list.as_array()
        .expect("a list")
        .iter()
        .map(|word| word.as_str().expect("a word").to_owned())
        .collect()
}

/// The object has exactly the properties of its schema, and the schema is
/// closed and requires them all but these.
fn assert_same_properties(schema: &Value, object: &Value, optional: &[&str]) {
    assert_eq!(schema["additionalProperties"], Value::Bool(false));
    assert_eq!(names(&schema["properties"]), names(object));
    let mut required = names(object);
    for name in optional {
        assert!(required.remove(*name), "{name}");
    }
    assert_eq!(words(&schema["required"]), required);
}

/// Fails for a keyword this test does not know. The names under `properties`
/// and `$defs` are not keywords.
fn check_keywords(schema: &Value) {
    let object = schema.as_object().expect("a schema is an object");
    for (keyword, value) in object {
        assert!(KNOWN_KEYWORDS.contains(&keyword.as_str()), "{keyword}");
        if keyword == "properties" || keyword == "$defs" {
            for member in value.as_object().expect("an object").values() {
                check_keywords(member);
            }
        }
        if keyword == "items" {
            check_keywords(value);
        }
    }
}

#[test]
fn the_schema_uses_known_keywords_only() {
    check_keywords(&schema());
}

#[test]
fn a_written_list_has_exactly_the_properties_of_the_schema() {
    let schema = schema();
    let document = written();
    assert_same_properties(&schema, &document, &[]);
    for name in ["schema_version", "kind"] {
        assert_eq!(schema["properties"][name]["const"], document[name]);
    }
    let entries = document["entries"].as_array().expect("a list");
    assert_eq!(entries.len(), 2);
    for entry in entries {
        // A list written before there were domains has none.
        assert_same_properties(&schema["$defs"]["entry"], entry, &["domain"]);
    }
}

#[test]
fn the_values_have_the_form_of_the_schema() {
    let schema = schema();
    let properties = &schema["$defs"]["entry"]["properties"];
    let roles: BTreeSet<String> = Role::all()
        .iter()
        .map(|role| role.as_str().to_owned())
        .collect();
    assert_eq!(words(&properties["role"]["enum"]), roles);
    let abilities: BTreeSet<String> = Ability::all()
        .iter()
        .map(|ability| ability.as_str().to_owned())
        .collect();
    assert_eq!(words(&properties["abilities"]["items"]["enum"]), abilities);
    assert_eq!(properties["node"]["pattern"], "^[a-z2-7]{52}$");
    assert_eq!(properties["label"]["maxLength"], 64);
    assert_eq!(properties["domain"]["maxLength"], 64);

    let document = written();
    let mut revoked = 0;
    for entry in document["entries"].as_array().expect("a list") {
        let node = entry["node"].as_str().expect("a node");
        assert_eq!(node.len(), 52);
        assert!(
            node.bytes()
                .all(|byte| byte.is_ascii_lowercase() || (b'2'..=b'7').contains(&byte))
        );
        assert!(entry["label"].is_string());
        assert!(entry["domain"].is_string());
        assert!(entry["added_at"].is_u64());
        assert!(entry["revoked_at"].is_u64() || entry["revoked_at"].is_null());
        if entry["revoked_at"].is_u64() {
            revoked += 1;
        }
    }
    assert_eq!(revoked, 1);
}
