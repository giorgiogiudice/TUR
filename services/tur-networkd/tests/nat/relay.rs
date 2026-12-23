// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The relay of the experiment with simulated home routers (README.md in this
//! directory). For tests only: it admits every node.
//!
//! It is the relay server of `iroh`, set up as `iroh::test_utils` does it, but
//! on an address other computers can reach, and with QUIC address discovery on
//! the port nodes expect it on. Without that, a node behind a router does not
//! find out which address the router gives it, and no direct path is possible.
//!
//! `certificate` writes a certificate that no authority signed, and its key.
//! `serve` runs the relay with them. They are two commands so that the relay
//! has the same certificate after it was started again.
//!
//! The log is one JSON object for each line, on the standard error output.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::{Args, Parser, Subcommand};
use iroh::{EndpointId, RelayUrl};
use iroh_relay::defaults::{DEFAULT_HTTP_PORT, DEFAULT_HTTPS_PORT, DEFAULT_RELAY_QUIC_PORT};
use iroh_relay::server::{
    Access, AccessControl, CertConfig, ClientRequest, ConnectionId, QuicConfig, RelayConfig,
    RelayUrls, Server, ServerConfig, TlsConfig,
};
use rustls_pki_types::pem::{Error as PemError, PemObject};
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use serde_json::{Value, json};
use tokio::signal::unix::{SignalKind, signal};
use tur_networkd::address::node_of;
use tur_networkd::log::now_ms;

const CERTIFICATE_FILE: &str = "relay-certificate.pem";
const KEY_FILE: &str = "relay-key.pem";

/// The command line.
#[derive(Debug, Parser)]
#[command(
    name = "tur-test-relay",
    about = "A relay for tests. It admits every node."
)]
struct Cli {
    /// What to do.
    #[command(subcommand)]
    command: Command,
}

/// The commands.
#[derive(Debug, Subcommand)]
enum Command {
    /// Write a certificate for the address, and its key, into the directory
    Certificate(Place),
    /// Run the relay until it is terminated
    Serve(Place),
}

/// Where the relay is, and where its certificate is.
#[derive(Debug, Args)]
struct Place {
    /// The IPv4 address of the relay
    #[arg(long, value_name = "ADDRESS")]
    address: Ipv4Addr,
    /// The directory of the certificate and the key
    #[arg(long, value_name = "DIR")]
    directory: PathBuf,
}

/// Admits every node, and writes down who comes and goes.
#[derive(Debug)]
struct Everybody;

impl AccessControl for Everybody {
    async fn on_connect(&self, request: &ClientRequest) -> Access {
        log_node("client_connected", &request.endpoint_id());
        Access::Allow
    }

    fn on_disconnect(&self, endpoint_id: EndpointId, _connection_id: ConnectionId) {
        log_node("client_disconnected", &endpoint_id);
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Certificate(place) => certificate(&place),
        Command::Serve(place) => serve(&place).await,
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(detail) => {
            log("failed", json!({ "detail": detail }));
            ExitCode::FAILURE
        }
    }
}

/// Writes the certificate and the key. Neither is ever replaced.
fn certificate(place: &Place) -> Result<(), String> {
    let made = rcgen::generate_simple_self_signed(vec![place.address.to_string()])
        .map_err(|error| error.to_string())?;
    for (name, text) in [
        (KEY_FILE, made.signing_key.serialize_pem()),
        (CERTIFICATE_FILE, made.cert.pem()),
    ] {
        let path = place.directory.join(name);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .and_then(|mut file| file.write_all(text.as_bytes()))
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

async fn serve(place: &Place) -> Result<(), String> {
    let mut terminate = signal(SignalKind::terminate()).map_err(|error| error.to_string())?;
    let mut server = Server::spawn(configuration(place)?)
        .await
        .map_err(|error| format!("{error:?}"))?;
    let text = |address: Option<SocketAddr>| address.map(|address| address.to_string());
    log(
        "ready",
        json!({
            "https": text(server.https_addr()),
            "http": text(server.http_addr()),
            "address_discovery": text(server.quic_addr()),
        }),
    );
    tokio::select! {
        _ = terminate.recv() => {}
        ended = server.join() => return Err(format!("the relay ended by itself: {ended:?}")),
    }
    server
        .shutdown()
        .await
        .map_err(|error| format!("{error:?}"))?;
    log("stopped", json!({}));
    Ok(())
}

fn configuration(place: &Place) -> Result<ServerConfig, String> {
    let url = format!("https://{}/", place.address)
        .parse::<RelayUrl>()
        .map_err(|error| format!("{error:?}"))?;
    let certificate = place.directory.join(CERTIFICATE_FILE);
    let pem = fs::read(&certificate).map_err(|error| error.to_string())?;
    let chain = CertificateDer::pem_slice_iter(&pem)
        .collect::<Result<Vec<CertificateDer<'static>>, PemError>>()
        .map_err(|error| error.to_string())?;
    let key = PrivateKeyDer::from_pem_file(place.directory.join(KEY_FILE))
        .map_err(|error| error.to_string())?;
    let server_config =
        rustls::ServerConfig::builder_with_provider(iroh_relay::tls::default_provider())
            .with_safe_default_protocol_versions()
            .map_err(|error| error.to_string())?
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .map_err(|error| error.to_string())?;

    // Plain HTTP answers only the question whether something intercepts it,
    // which nodes ask on port 80 of the relay.
    let mut relay = RelayConfig::new((place.address, DEFAULT_HTTP_PORT));
    relay.tls = Some(TlsConfig::new(
        (place.address, DEFAULT_HTTPS_PORT),
        CertConfig::Manual { server_config },
    ));
    relay.key_cache_capacity = Some(1024);
    relay.access = Arc::new(Everybody);
    relay.relay_urls = Some(RelayUrls::new([url]).map_err(|error| format!("{error:?}"))?);

    let mut config = ServerConfig::default();
    config.relay = Some(relay);
    // It uses the certificate of the relay.
    config.quic = Some(QuicConfig::new((place.address, DEFAULT_RELAY_QUIC_PORT)));
    Ok(config)
}

/// A node by the same fingerprint as in the logs of the daemons.
fn log_node(event: &str, node: &EndpointId) {
    log(event, json!({ "node": node_of(node).fingerprint() }));
}

fn log(event: &str, mut fields: Value) {
    fields["event"] = Value::from(event);
    fields["time_ms"] = Value::from(now_ms());
    let _ = writeln!(std::io::stderr().lock(), "{fields}");
}
