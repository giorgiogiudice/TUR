// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The one place that builds what the core takes.
//!
//! When the core changes, this file is to be adapted first. It touches:
//!
//! * `identity::load`, `identity::KEY_FILE`, `NodeSecret::node_id`; and the
//!   form of the key file, because the core does not give out the seed, which
//!   the transport needs ([`load_identity`]);
//! * `NodeState::load`, `NodeState::save`, `StateFile`;
//! * `Node::new` ([`new_node`]), with a store of [`crate::store`], which is the
//!   core's own `DirStore` in the core's own place;
//! * `files::StateLock` ([`lock_state`]);
//! * every variant of `Event` and `Command`, each built in one function here;
//! * `pairing::PairSecret::from_bytes`, `pairing::Ticket`;
//! * `encoding::{hex_encode, hex_decode_array}`;
//! * `seal::SealRandom::from_bytes` ([`seal_random`]), and every variant of
//!   `SealedCommand`.
//!
//! What the core gives back is read elsewhere, and with a final arm for what
//! this version does not know: `Action` in [`crate::daemon`], `Notice` in
//! [`crate::notices`]. Sites are published, exported and imported with the
//! core's functions in [`crate::sites`] and [`crate::daemon`], and read by
//! [`crate::gateway`]. `StateFile` is never taken apart: it is passed to
//! `NodeState::save` as it is, so a new kind of file needs no change; only the
//! site book has a second way to the disk, `files::write_atomic` in
//! [`crate::sites::save_book`]. Sites are sealed, opened and signed with the
//! core's functions in [`crate::sites`], [`crate::sealed`] and
//! [`crate::daemon`]. Also used elsewhere: `wire::{Open,
//! FrameDecoder, encode_frame, encode_body, decode_body}` in [`crate::links`],
//! `record::AddrHint` in [`crate::address`], and `Node::{handle, state, link,
//! stream_count, id, wrong_blobs, store, replication, sealed_version,
//! reads_kept}` in [`crate::daemon`].

use std::fs;
use std::path::Path;

use iroh::SecretKey;
use ring::rand::{SecureRandom, SystemRandom};
use serde::Deserialize;
use tur_network::backoff::PathKind;
use tur_network::blobstore::BlobStore;
use tur_network::encoding::{hex_decode_array, hex_encode};
use tur_network::envelope::Envelope;
use tur_network::files::StateLock;
use tur_network::identity::{self, KEY_FILE};
use tur_network::pairing::{PairSecret, Ticket};
use tur_network::record::{Ability, AddrHint};
use tur_network::seal::SealRandom;
use tur_network::sealkeys::PrintedKey;
use tur_network::settings::HostingSealed;
use tur_network::trust::Role;
use tur_network::{
    Command, Event, NetworkCode, NetworkError, Node, NodeId, NodeSecret, NodeState, SealedCommand,
    SiteId, StateFile,
};

use crate::errors::{Failure, ShellCode};

/// The key of this node in the two forms that are needed. Both are the same
/// key: [`load_identity`] makes sure of it.
pub struct Identity {
    /// For the core.
    pub node: NodeSecret,
    /// For the transport.
    pub transport: SecretKey,
}

/// The one property of the key file that is read here. The core has checked
/// the file as a whole before.
#[derive(Deserialize)]
struct SeedOnly {
    seed: String,
}

/// Reads the key of this node from the state directory.
///
/// # Errors
///
/// Those of `tur_network::identity::load`, and
/// [`ShellCode::IdentityMismatch`] if the transport would be another node
/// with this key than the core.
pub fn load_identity(directory: &Path) -> Result<Identity, Failure> {
    let path = directory.join(KEY_FILE);
    let node = identity::load(&path)?;
    let mut bytes = fs::read(&path).map_err(|error| {
        NetworkError::new(
            NetworkCode::StateUnreadable,
            format!("cannot read {}: {error}", path.display()),
        )
    })?;
    let parsed = serde_json::from_slice::<SeedOnly>(&bytes);
    wipe(&mut bytes);
    // The message of the parser could quote the seed, so it is not used.
    let document = parsed.map_err(|_| unusable_key())?;
    let seed = hex_decode_array::<32>(&document.seed);
    let mut text = document.seed.into_bytes();
    wipe(&mut text);
    let mut seed = seed.ok_or_else(unusable_key)?;
    let transport = SecretKey::from_bytes(&seed);
    wipe(&mut seed);
    check_same_node(&node.node_id(), &transport)?;
    Ok(Identity { node, transport })
}

fn unusable_key() -> NetworkError {
    NetworkError::new(NetworkCode::KeyFormat, "the key file changed while read")
}

/// Overwrites a copy of the seed that is not needed any more.
pub fn wipe(bytes: &mut [u8]) {
    bytes.fill(0);
    // Keeps the compiler from leaving the line above out.
    let _ = std::hint::black_box(bytes);
}

/// Makes sure that the transport proves the identity the core speaks of.
///
/// # Errors
///
/// [`ShellCode::IdentityMismatch`].
pub fn check_same_node(node: &NodeId, transport: &SecretKey) -> Result<(), Failure> {
    if transport.public().as_bytes() == node.as_bytes() {
        return Ok(());
    }
    Err(Failure::new(
        ShellCode::IdentityMismatch,
        "the public keys differ",
    ))
}

/// Makes sure that this is the only program that changes a state directory. The
/// commands of `tur-network` that write take the same lock.
///
/// # Errors
///
/// [`ShellCode::AlreadyRunning`], and `NetworkCode::StateUnwritable`.
pub fn lock_state(directory: &Path) -> Result<StateLock, Failure> {
    StateLock::acquire(directory).map_err(|error| {
        if error.code == NetworkCode::StateInUse {
            Failure::new(ShellCode::AlreadyRunning, error.detail)
        } else {
            error.into()
        }
    })
}

/// Reads what the node remembers. `now` is in Unix seconds.
///
/// # Errors
///
/// Those of `NodeState::load`.
pub fn load_state(directory: &Path, now: u64) -> Result<NodeState, Failure> {
    Ok(NodeState::load(directory, now)?)
}

/// Writes one part of what the node remembers.
///
/// # Errors
///
/// Those of `NodeState::save`.
pub fn save_state(node: &Node, file: StateFile, directory: &Path) -> Result<(), Failure> {
    Ok(node.state().save(file, directory)?)
}

/// The node itself.
pub fn new_node(
    secret: NodeSecret,
    label: &str,
    state: NodeState,
    store: Box<dyn BlobStore>,
) -> Node {
    Node::new(secret, label, state, store)
}

/// `N` bytes of the random generator of the operating system.
///
/// # Errors
///
/// `NetworkCode::RandomUnavailable`.
pub fn random_bytes<const N: usize>(random: &SystemRandom) -> Result<[u8; N], Failure> {
    let mut bytes = [0u8; N];
    random.fill(&mut bytes).map_err(|_| {
        NetworkError::new(
            NetworkCode::RandomUnavailable,
            "the operating system gave no random bytes",
        )
    })?;
    Ok(bytes)
}

/// The random bytes for one command about a sealed site: a read key and a
/// generation, in case new ones are due.
///
/// # Errors
///
/// `NetworkCode::RandomUnavailable`.
pub fn seal_random(random: &SystemRandom) -> Result<SealRandom, Failure> {
    let mut bytes: [u8; 48] = random_bytes(random)?;
    let drawn = SealRandom::from_bytes(bytes);
    wipe(&mut bytes);
    Ok(drawn)
}

/// The identifier of a new message.
///
/// # Errors
///
/// `NetworkCode::RandomUnavailable`.
pub fn new_message_id(random: &SystemRandom) -> Result<String, Failure> {
    let bytes: [u8; 16] = random_bytes(random)?;
    Ok(hex_encode(&bytes))
}

/// Time has passed.
///
/// # Errors
///
/// `NetworkCode::RandomUnavailable`.
pub fn tick(random: &SystemRandom) -> Result<Event, Failure> {
    let bytes: [u8; 8] = random_bytes(random)?;
    Ok(Event::Tick {
        jitter: u64::from_be_bytes(bytes),
        random: random_bytes(random)?,
    })
}

/// There is a connection.
pub fn connected(peer: NodeId, path: PathKind) -> Event {
    Event::Connected { peer, path }
}

/// An attempt to connect failed.
pub fn connect_failed(peer: NodeId) -> Event {
    Event::ConnectFailed { peer }
}

/// A connection ended.
pub fn disconnected(peer: NodeId) -> Event {
    Event::Disconnected { peer }
}

/// A stream this node asked for is open.
pub fn own_stream(stream: u64, remote: NodeId, protocol: String, token: u64) -> Event {
    Event::StreamOpened {
        stream,
        remote,
        protocol,
        by_remote: false,
        token: Some(token),
    }
}

/// Another node opened a stream.
pub fn remote_stream(stream: u64, remote: NodeId, protocol: String) -> Event {
    Event::StreamOpened {
        stream,
        remote,
        protocol,
        by_remote: true,
        token: None,
    }
}

/// A stream could not be opened.
pub fn open_failed(token: u64) -> Event {
    Event::OpenFailed { token }
}

/// A frame arrived.
pub fn frame(stream: u64, body: Vec<u8>) -> Event {
    Event::Frame { stream, body }
}

/// A stream ended.
pub fn stream_closed(stream: u64) -> Event {
    Event::StreamClosed { stream }
}

/// Create an invitation. The other node may connect and send messages. With
/// `confirm` it is trusted only after the person here has confirmed it.
pub fn create_invitation(
    secret: [u8; 16],
    role: Role,
    label: Option<String>,
    confirm: bool,
    minutes: u64,
) -> Event {
    Event::Command(Command::CreateInvitation {
        secret: PairSecret::from_bytes(secret),
        role,
        abilities: vec![Ability::Connect, Ability::Message],
        label,
        confirm,
        lifetime: minutes.saturating_mul(60),
    })
}

/// Use a ticket.
pub fn join(ticket: Ticket, role: Role) -> Event {
    Event::Command(Command::Join { ticket, role })
}

/// The person compared the digits and trusts the node.
pub fn confirm_pairing(peer: NodeId) -> Event {
    Event::Command(Command::ConfirmPairing { peer })
}

/// The person does not want the pairing that waits.
pub fn reject_pairing(peer: NodeId) -> Event {
    Event::Command(Command::RejectPairing { peer })
}

/// Send a message.
pub fn send_message(id: String, to: NodeId, body: String) -> Event {
    Event::Command(Command::SendMessage { id, to, body })
}

/// Stop trusting a node.
pub fn revoke(peer: NodeId) -> Event {
    Event::Command(Command::RevokePeer { peer })
}

/// Switch participation on or off.
pub fn set_enabled(enabled: bool) -> Event {
    Event::Command(Command::SetEnabled(enabled))
}

/// Where this node can be reached.
pub fn set_addresses(hints: Vec<AddrHint>) -> Event {
    Event::Command(Command::SetAddresses { hints })
}

/// Change what a node may do and what it shares its fate with.
pub fn set_peer(peer: NodeId, abilities: Vec<Ability>, domain: Option<String>) -> Event {
    Event::Command(Command::SetPeer {
        peer,
        abilities,
        domain,
    })
}

/// Change whether and how much is kept for others.
pub fn set_hosting(enabled: bool, quota_bytes: u64, per_peer_bytes: u64) -> Event {
    Event::Command(Command::SetHosting {
        enabled,
        quota_bytes,
        per_peer_bytes,
    })
}

/// A version of a site is in the store and signed.
pub fn published_site(envelope: Envelope) -> Event {
    Event::Command(Command::PublishedSite { envelope })
}

/// Ask for copies on other nodes.
pub fn set_replication(site: SiteId, copies: u8) -> Event {
    Event::Command(Command::SetReplication { site, copies })
}

/// Fetch a site.
pub fn fetch_site(site: SiteId, from: Option<NodeId>) -> Event {
    Event::Command(Command::FetchSite { site, from })
}

/// Withdraw versions of a site.
pub fn withdraw_site(envelope: Envelope) -> Event {
    Event::Command(Command::WithdrawSite { envelope })
}

/// Give up the copy of a site that was fetched or imported.
pub fn unpin_site(site: SiteId) -> Event {
    Event::Command(Command::UnpinSite { site })
}

fn sealed(command: SealedCommand) -> Event {
    Event::Command(Command::Sealed(command))
}

/// A site that was created is sealed.
pub fn create_sealed(site: SiteId, random: SealRandom) -> Event {
    sealed(SealedCommand::Create { site, random })
}

/// Make sure that there is a key for the next version of a sealed site.
pub fn prepare_sealed(site: SiteId, random: SealRandom) -> Event {
    sealed(SealedCommand::Prepare { site, random })
}

/// Give a node the key of a sealed site.
pub fn share_sealed(site: SiteId, with: NodeId) -> Event {
    sealed(SealedCommand::Share { site, with })
}

/// Give a node no more keys of a sealed site.
pub fn unshare_sealed(site: SiteId, node: NodeId) -> Event {
    sealed(SealedCommand::Unshare { site, node })
}

/// Begin a new epoch with the next version of a sealed site.
pub fn rotate_sealed(site: SiteId) -> Event {
    sealed(SealedCommand::Rotate { site })
}

/// Give every chunk of a sealed site another key with its next version.
pub fn reseal(site: SiteId, random: SealRandom) -> Event {
    sealed(SealedCommand::Reseal { site, random })
}

/// Take a read key that was printed.
pub fn take_key(key: PrintedKey) -> Event {
    sealed(SealedCommand::TakeKey { key })
}

/// Change the settings about sealed sites.
pub fn configure_sealed(sealed_keys: bool, hosting_sealed: HostingSealed) -> Event {
    sealed(SealedCommand::Configure {
        sealed_keys,
        hosting_sealed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Scratch;

    #[test]
    fn a_state_directory_can_be_locked_once() {
        let scratch = Scratch::new("lock");
        let first = lock_state(scratch.path()).expect("locked");
        let failure = lock_state(scratch.path()).expect_err("locked already");
        assert_eq!(failure.code, ShellCode::AlreadyRunning.as_str());
        drop(first);
        assert!(lock_state(scratch.path()).is_ok());
    }

    #[test]
    fn every_tick_has_new_random_bytes() {
        let random = SystemRandom::new();
        let drawn = || match tick(&random).expect("random") {
            Event::Tick { random, .. } => random,
            other => panic!("not a tick: {other:?}"),
        };
        assert_ne!(drawn(), drawn());
    }

    #[test]
    fn every_sealing_command_has_new_random_bytes() {
        let random = SystemRandom::new();
        let one = seal_random(&random).expect("random");
        let other = seal_random(&random).expect("random");
        assert!(one != other);
        assert!(one != SealRandom::from_bytes([0; 48]));
    }

    // RFC 8032 section 7.1, test 1.
    const SEED: &str = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
    const PUBLIC: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";

    #[test]
    fn the_transport_and_the_core_derive_the_same_identity() {
        let seed = hex_decode_array::<32>(SEED).expect("the seed");
        let node = NodeSecret::from_seed(seed).node_id();
        let transport = SecretKey::from_bytes(&seed);
        assert_eq!(hex_encode(node.as_bytes()), PUBLIC);
        assert_eq!(hex_encode(transport.public().as_bytes()), PUBLIC);
        assert_eq!(check_same_node(&node, &transport), Ok(()));

        let other = SecretKey::from_bytes(&[1; 32]);
        let failure = check_same_node(&node, &other).expect_err("another node");
        assert_eq!(failure.code, ShellCode::IdentityMismatch.as_str());
    }

    #[test]
    fn message_identifiers_have_the_form_the_core_expects() {
        let random = SystemRandom::new();
        let id = new_message_id(&random).expect("random");
        assert!(hex_decode_array::<16>(&id).is_some(), "{id}");
        assert_ne!(new_message_id(&random).expect("random"), id);
    }
}
