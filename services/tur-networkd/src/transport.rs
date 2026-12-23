// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The socket: everything that exists only while this computer takes part.
//!
//! A [`Transport`] is made when participation is switched on and is dropped
//! when it is switched off, so there is no state in which it is off and
//! something listens.
//!
//! # Who is contacted
//!
//! Only nodes the core names, and the relays in the settings of this computer.
//! That is not a matter of course. `iroh` is made to find nodes through public
//! servers, and this module leaves out all of that:
//!
//! * [`presets::Minimal`] brings no address lookup and no relay; the presets
//!   that do are not mentioned anywhere in this component.
//! * The relay mode is `Disabled`, or `Custom` with exactly the relays of the
//!   settings. There is no default to fall back to.
//! * The resolver of `iroh` asks public name servers when those of the system
//!   do not answer, also with the minimal preset. [`resolver`] switches that
//!   off, so the name of a relay is looked up only where this computer looks
//!   up every name.
//! * No router is asked to forward a port.
//!
//! The certificate of a relay is always checked. A relay whose certificate no
//! public authority signed is accepted if the certificate is in the file the
//! daemon was started with ([`Config::relay_ca`]).

use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

use iroh::dns::DnsResolver;
use iroh::endpoint::{Connection, PortmapperConfig, QuicTransportConfig, VarInt, presets};
use iroh::tls::CaTlsConfig;
use iroh::{Endpoint, EndpointAddr, RelayMode, RelayUrl, SecretKey, Watcher};
use rustls_pki_types::CertificateDer;
use rustls_pki_types::pem::{Error as PemError, PemObject};
use tokio::sync::mpsc;
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::timeout;
use tur_names::wire::PROTOCOL as LEDGER_ALPN;
use tur_network::NodeId;
use tur_network::record::AddrHint;

use crate::address;
use crate::config::Config;
use crate::errors::{Failure, ShellCode};
use crate::links::LinkEvent;
use crate::names::Names;
use crate::names::link::{Dialler, LinkEvent as LedgerEvent};

/// The name of the protocol in the handshake.
pub const ALPN: &[u8] = b"tur/1";

/// How many streams the other node may have open on one connection.
pub const MAX_REMOTE_STREAMS: u32 = 32;

/// How long an attempt to connect may take, either way.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How many other nodes may be in the middle of connecting.
const MAX_HANDSHAKES: usize = 32;

/// How many bytes may be on their way to this node on one stream and on one
/// connection. A frame can be larger, up to `wire::MAX_FRAME` (1 MiB, a tree
/// manifest), because it is taken in as it arrives. The chunks of files have
/// 256 KiB. On a link with a delay of 100 ms there and back, the window of a
/// stream allows about 2.5 MB in a second.
const STREAM_WINDOW: u32 = 256 * 1024;
const CONNECTION_WINDOW: u32 = 2 * 1024 * 1024;

const BIND_TIMEOUT: Duration = Duration::from_secs(10);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

/// The open socket of this node.
pub struct Transport {
    endpoint: Endpoint,
    generation: u64,
    relays: Vec<RelayUrl>,
    allow_loopback: bool,
    tasks: JoinSet<()>,
    events: mpsc::Sender<LinkEvent>,
}

impl Transport {
    /// Opens the socket and starts to accept connections, which are reported
    /// with `generation`. If there is a ledger of names, its task is told that
    /// the socket is open. If this node is a witness of it, connections of the
    /// ledger protocol are accepted as well, and go to that task and never to
    /// `events`. If it is not, that protocol is not offered, so an attempt
    /// already fails in the handshake.
    ///
    /// # Errors
    ///
    /// [`ShellCode::RelayUnusable`] and [`ShellCode::BindFailed`].
    pub async fn bind(
        config: &Config,
        relays: &[String],
        key: SecretKey,
        generation: u64,
        events: mpsc::Sender<LinkEvent>,
        names: Option<&Names>,
    ) -> Result<Transport, Failure> {
        let relays = parse_relays(relays)?;
        let mode = if relays.is_empty() {
            RelayMode::Disabled
        } else {
            RelayMode::custom(relays.clone())
        };
        let ledger = names.filter(|names| names.accepts());
        let mut alpns = vec![ALPN.to_vec()];
        if ledger.is_some() {
            alpns.push(LEDGER_ALPN.as_bytes().to_vec());
        }
        let mut builder = Endpoint::builder(presets::Minimal)
            .secret_key(key)
            .alpns(alpns)
            .relay_mode(mode)
            .dns_resolver(resolver())
            .portmapper_config(PortmapperConfig::Disabled)
            .transport_config(quic_config());
        if let Some(file) = &config.relay_ca {
            builder = builder.ca_tls_config(relay_authorities(file)?);
        }
        if let Some(tls) = &config.testing.relay_tls {
            builder = builder.ca_tls_config(tls.clone());
        }
        if config.testing.relay_only {
            builder = builder.clear_ip_transports();
        } else if let Some(address) = config.bind {
            // Without this the other address family would stay open as well.
            builder = builder
                .clear_ip_transports()
                .bind_addr(address)
                .map_err(|error| Failure::new(ShellCode::BindFailed, error))?;
        }
        let endpoint = timeout(BIND_TIMEOUT, builder.bind())
            .await
            .map_err(|_| Failure::new(ShellCode::BindFailed, "it took too long"))?
            .map_err(|error| Failure::new(ShellCode::BindFailed, error))?;
        if let Some(names) = names {
            // Before anything is accepted, so that the task knows this binding
            // when the first connection is reported.
            let dialler = Dialler {
                endpoint: endpoint.clone(),
                generation,
                relays: relays.clone(),
                allow_loopback: config.allow_loopback,
            };
            let _ = names.events().send(LedgerEvent::Opened(dialler)).await;
        }
        let mut tasks: JoinSet<()> = JoinSet::new();
        tasks.spawn(accept(
            endpoint.clone(),
            generation,
            events.clone(),
            ledger.map(|names| names.events().clone()),
        ));
        tasks.spawn(watch_addresses(
            endpoint.watch_addr(),
            generation,
            events.clone(),
        ));
        Ok(Transport {
            endpoint,
            generation,
            relays,
            allow_loopback: config.allow_loopback,
            tasks,
            events,
        })
    }

    /// Which binding of the socket this is.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The addresses of the sockets.
    pub fn listening(&self) -> Vec<SocketAddr> {
        self.endpoint.bound_sockets()
    }

    /// Where this node can be reached now.
    pub fn hints(&self) -> Vec<AddrHint> {
        self.hints_of(&self.endpoint.addr())
    }

    /// Where this node can be reached, given what the transport found out.
    pub fn hints_of(&self, known: &EndpointAddr) -> Vec<AddrHint> {
        address::hints(known, &self.listening(), self.allow_loopback)
    }

    /// Starts to dial a node, and reports the end of the attempt. `None` if
    /// there is no address to dial.
    pub fn dial(&mut self, peer: NodeId, attempt: u64, hints: &[AddrHint]) -> Option<AbortHandle> {
        while self.tasks.try_join_next().is_some() {}
        let target = address::target(&peer, hints, &self.relays, self.allow_loopback)?;
        let endpoint = self.endpoint.clone();
        let events = self.events.clone();
        Some(self.tasks.spawn(async move {
            let result = timeout(CONNECT_TIMEOUT, endpoint.connect(target, ALPN)).await;
            let connection: Option<Connection> = result.ok().and_then(Result::ok);
            let event = LinkEvent::Dialled {
                peer,
                attempt,
                connection,
            };
            let _ = events.send(event).await;
        }))
    }

    /// Stops accepting and dialling, tells the other nodes, and closes the
    /// socket.
    pub async fn close(mut self) {
        self.tasks.shutdown().await;
        let _ = timeout(CLOSE_TIMEOUT, self.endpoint.close()).await;
    }
}

/// The relays of the settings in the form of the transport.
fn parse_relays(relays: &[String]) -> Result<Vec<RelayUrl>, Failure> {
    let mut parsed: Vec<RelayUrl> = Vec::new();
    for relay in relays {
        let url = relay
            .parse::<RelayUrl>()
            .map_err(|error| Failure::new(ShellCode::RelayUnusable, format!("{relay}: {error}")))?;
        parsed.push(url);
    }
    Ok(parsed)
}

/// The public authorities, and the certificates in this file.
fn relay_authorities(file: &Path) -> Result<CaTlsConfig, Failure> {
    let unusable = |detail: String| {
        Failure::new(
            ShellCode::RelayUnusable,
            format!("{}: {detail}", file.display()),
        )
    };
    let certificates = read_certificates(file).map_err(|error| unusable(error.to_string()))?;
    if certificates.is_empty() {
        return Err(unusable("there is no certificate in it".to_owned()));
    }
    Ok(CaTlsConfig::embedded().with_extra_roots(certificates))
}

fn read_certificates(file: &Path) -> Result<Vec<CertificateDer<'static>>, PemError> {
    CertificateDer::pem_file_iter(file)?.collect()
}

/// Looks up names where this computer looks them up, and nowhere else.
fn resolver() -> DnsResolver {
    DnsResolver::builder()
        .with_system_defaults()
        .disable_fallback()
        .build()
}

fn quic_config() -> QuicTransportConfig {
    QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(VarInt::from_u32(MAX_REMOTE_STREAMS))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .stream_receive_window(VarInt::from_u32(STREAM_WINDOW))
        .receive_window(VarInt::from_u32(CONNECTION_WINDOW))
        .build()
}

/// Accepts connections until the endpoint is closed. Where one goes is decided
/// by the protocol both sides agreed on in the handshake.
async fn accept(
    endpoint: Endpoint,
    generation: u64,
    events: mpsc::Sender<LinkEvent>,
    ledger: Option<mpsc::Sender<LedgerEvent>>,
) {
    let mut handshakes: JoinSet<()> = JoinSet::new();
    while let Some(incoming) = endpoint.accept().await {
        while handshakes.try_join_next().is_some() {}
        if handshakes.len() >= MAX_HANDSHAKES {
            incoming.refuse();
            continue;
        }
        let events = events.clone();
        let ledger = ledger.clone();
        handshakes.spawn(async move {
            let Ok(Ok(connection)) = timeout(CONNECT_TIMEOUT, incoming).await else {
                return;
            };
            if connection.alpn() == ALPN {
                let event = LinkEvent::Accepted {
                    generation,
                    connection,
                };
                let _ = events.send(event).await;
            } else if connection.alpn() == LEDGER_ALPN.as_bytes()
                && let Some(ledger) = ledger
            {
                let event = LedgerEvent::Accepted {
                    generation,
                    connection,
                };
                let _ = ledger.send(event).await;
            }
        });
    }
}

/// Reports every change of the addresses until the endpoint is gone.
async fn watch_addresses(
    mut watcher: impl Watcher<Value = EndpointAddr>,
    generation: u64,
    events: mpsc::Sender<LinkEvent>,
) {
    while let Ok(address) = watcher.updated().await {
        let event = LinkEvent::AddressesChanged {
            generation,
            address,
        };
        if events.send(event).await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Scratch;

    #[test]
    fn relays_are_checked_before_anything_is_opened() {
        let good = ["https://relay.example".to_owned()];
        assert_eq!(parse_relays(&good).expect("a relay").len(), 1);
        assert_eq!(parse_relays(&[]), Ok(Vec::new()));
        let failure = parse_relays(&["not a relay".to_owned()]).expect_err("no relay");
        assert_eq!(failure.code, ShellCode::RelayUnusable.as_str());
    }

    #[test]
    fn a_file_without_a_certificate_is_refused() {
        let scratch = Scratch::new("relay-ca");
        let file = scratch.path().join("relay.pem");
        let refused = |file: &Path| relay_authorities(file).expect_err("refused").code;
        let code = ShellCode::RelayUnusable.as_str();
        assert_eq!(refused(&file), code);
        for text in [
            "",
            "no certificate",
            "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n",
        ] {
            std::fs::write(&file, text).expect("written");
            assert_eq!(refused(&file), code, "{text}");
        }
        let text = "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n";
        std::fs::write(&file, text.repeat(2)).expect("written");
        assert_eq!(read_certificates(&file).expect("read").len(), 2);
    }

    /// The names of the presets and modes that contact servers nobody chose
    /// must not appear in this file.
    #[test]
    fn nothing_here_uses_a_server_that_is_not_in_the_settings() {
        let source = include_str!("transport.rs");
        let code = source.split("#[cfg(test)]").next().unwrap_or_default();
        for word in ["presets::N0", "RelayMode::Default", "RelayMode::Staging"] {
            assert!(!code.contains(word), "{word}");
        }
        assert_eq!(code.matches("Endpoint::builder(").count(), 1);
        assert!(code.contains("Endpoint::builder(presets::Minimal)"));
        assert!(code.contains(".disable_fallback()"));
    }
}
