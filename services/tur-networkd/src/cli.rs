// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The command line: `run` is the daemon, everything else asks a running one.
//!
//! The exit code is 0 if it was done, 1 if it was not, and 2 for a command
//! line that cannot be understood.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::signal::unix::{SignalKind, signal};
use tur_network::trust::Role;

use crate::client::Client;
use crate::config::{Config, default_control, default_state_dir};
use crate::control::{
    self, Call, DEFAULT_MESSAGES, DEFAULT_MINUTES, MAX_MINUTES, MAX_RETURNED_MESSAGES, Nothing,
};
use crate::errors::{Failure, ShellCode};

const SUCCESS: u8 = 0;
const FAILURE: u8 = 1;
const USAGE: u8 = 2;

/// The command line.
#[derive(Debug, Parser)]
#[command(
    name = "tur-networkd",
    version,
    about = "TUR Network: connects this computer with the nodes it trusts. \"run\" is the daemon; \
             the other commands ask a daemon that is running."
)]
pub struct Cli {
    /// What to do.
    #[command(subcommand)]
    pub command: Command,
    /// The control socket [default: $XDG_RUNTIME_DIR/tur-network/control.sock]
    #[arg(long, value_name = "PATH", global = true)]
    pub control: Option<PathBuf>,
}

/// The commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the daemon in the foreground
    Run(RunArgs),
    /// Show how the daemon and its connections are
    Status(OutputArgs),
    /// Switch participation on
    Enable(OutputArgs),
    /// Switch participation off and close every connection
    Disable(OutputArgs),
    /// Create an invitation for another node
    Invite(InviteArgs),
    /// Use a ticket from another node
    Join(JoinArgs),
    /// List the trusted and the revoked nodes
    Peers(OutputArgs),
    /// Stop trusting a node
    Revoke(RevokeArgs),
    /// Send a message to a trusted node
    Send(SendArgs),
    /// Show the messages that arrived
    Mailbox(MailboxArgs),
    /// Show what happens until interrupted, one JSON object for each line
    Watch,
    /// Stop the daemon
    Shutdown(OutputArgs),
}

/// Options of `run`.
#[derive(Debug, Args)]
pub struct RunArgs {
    /// The state directory [default: $XDG_STATE_HOME/tur-network]
    #[arg(long, value_name = "DIR")]
    pub state_dir: Option<PathBuf>,
    /// The only address to listen on, such as 192.0.2.7:4433 [default: every
    /// address, on a port the system chooses]
    #[arg(long, value_name = "ADDRESS")]
    pub bind: Option<SocketAddr>,
    /// A PEM file with certificates to accept for relays, in addition to those
    /// of the public authorities. For a relay with a certificate of its own
    #[arg(long, value_name = "FILE")]
    pub relay_ca: Option<PathBuf>,
    /// What this node calls itself when it pairs
    #[arg(long, value_name = "NAME", default_value = "")]
    pub label: String,
    /// Tell peers loopback addresses too, and dial them. For tests
    #[arg(long)]
    pub allow_loopback: bool,
    /// Run even as root. For tests in network namespaces
    #[arg(long)]
    pub allow_root: bool,
    /// Write whole node identifiers to the log
    #[arg(long)]
    pub verbose_ids: bool,
}

/// How to print.
#[derive(Debug, Clone, Copy, Args)]
pub struct OutputArgs {
    /// Print the result as JSON
    #[arg(long)]
    pub json: bool,
}

/// Options of `invite`.
#[derive(Debug, Args)]
pub struct InviteArgs {
    /// Whose node is invited
    #[arg(long, value_enum, value_name = "ROLE")]
    pub role: RoleArg,
    /// What to call it here [default: what it calls itself]
    #[arg(long, value_name = "NAME")]
    pub label: Option<String>,
    /// For how many minutes the ticket is valid
    #[arg(
        long,
        value_name = "N",
        default_value_t = DEFAULT_MINUTES,
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_MINUTES))
    )]
    pub minutes: u32,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `join`.
#[derive(Debug, Args)]
pub struct JoinArgs {
    /// The ticket, or - to read it from the standard input, where other users
    /// of this computer cannot see it
    pub ticket: String,
    /// Whose node created the ticket
    #[arg(long, value_enum, value_name = "ROLE")]
    pub role: RoleArg,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `revoke`.
#[derive(Debug, Args)]
pub struct RevokeArgs {
    /// The identifier of the node
    pub node: String,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `send`.
#[derive(Debug, Args)]
pub struct SendArgs {
    /// The identifier of the node
    pub to: String,
    /// The text, or - to read it from the standard input, where other users of
    /// this computer cannot see it
    pub body: String,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `mailbox`.
#[derive(Debug, Args)]
pub struct MailboxArgs {
    /// Remove the messages that are shown
    #[arg(long)]
    pub clear: bool,
    /// How many messages to show, the oldest first
    #[arg(
        long,
        value_name = "N",
        default_value_t = DEFAULT_MESSAGES,
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_RETURNED_MESSAGES))
    )]
    pub limit: u32,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Whose node it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RoleArg {
    /// A node of the same person
    OwnNode,
    /// A node of somebody else
    Peer,
}

impl From<RoleArg> for Role {
    fn from(role: RoleArg) -> Role {
        match role {
            RoleArg::OwnNode => Role::OwnNode,
            RoleArg::Peer => Role::Peer,
        }
    }
}

/// Runs the program with these arguments and returns its exit code.
pub fn run<I, T>(arguments: I) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(arguments) {
        Ok(cli) => cli,
        Err(error) => {
            // Also --help and --version, which are no failures.
            let _ = error.print();
            return if error.use_stderr() { USAGE } else { SUCCESS };
        }
    };
    match execute(cli) {
        Ok(()) => SUCCESS,
        Err(failure) => {
            let _ = writeln!(std::io::stderr().lock(), "{failure}");
            FAILURE
        }
    }
}

fn execute(cli: Cli) -> Result<(), Failure> {
    let control = cli
        .control
        .or_else(|| default_control(std::env::var_os("XDG_RUNTIME_DIR").as_deref()))
        .ok_or_else(|| {
            Failure::new(
                ShellCode::SocketUnusable,
                "XDG_RUNTIME_DIR is not set; use --control",
            )
        })?;
    if let Command::Run(arguments) = cli.command {
        return run_daemon(arguments, control);
    }
    let mut client = Client::connect(&control)?;
    let mut stdout = std::io::stdout().lock();
    ask(cli.command, &mut client, &mut stdout)
}

fn run_daemon(arguments: RunArgs, control: PathBuf) -> Result<(), Failure> {
    let state_home = std::env::var_os("XDG_STATE_HOME");
    let home = std::env::var_os("HOME");
    let state_dir = arguments
        .state_dir
        .or_else(|| default_state_dir(state_home.as_deref(), home.as_deref()))
        .ok_or_else(|| {
            Failure::new(
                ShellCode::Internal,
                "there is no state directory; use --state-dir",
            )
        })?;
    let mut config = Config::new(state_dir, control);
    config.bind = arguments.bind;
    config.relay_ca = arguments.relay_ca;
    config.label = arguments.label;
    config.allow_loopback = arguments.allow_loopback;
    config.allow_root = arguments.allow_root;
    config.verbose_ids = arguments.verbose_ids;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| Failure::new(ShellCode::Internal, error))?;
    let result = runtime.block_on(async {
        let mut terminate = signal(SignalKind::terminate()).map_err(no_signals)?;
        let mut interrupt = signal(SignalKind::interrupt()).map_err(no_signals)?;
        let shutdown = async move {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = interrupt.recv() => {}
            }
        };
        crate::daemon::run(config, shutdown).await
    });
    // The transport may still have threads that wait for the system.
    runtime.shutdown_timeout(Duration::from_secs(1));
    result
}

fn no_signals(error: std::io::Error) -> Failure {
    Failure::new(ShellCode::Internal, error)
}

/// Asks the daemon and prints the answer.
fn ask(command: Command, client: &mut Client, out: &mut impl Write) -> Result<(), Failure> {
    match command {
        // Handled before there is a client.
        Command::Run(_) => Ok(()),
        Command::Status(output) => {
            let value = client.call(&Call::Status(Nothing {}))?;
            show(out, output, value, status_text)
        }
        Command::Enable(output) => {
            let value = client.call(&Call::Enable(Nothing {}))?;
            show(out, output, value, participation_text)
        }
        Command::Disable(output) => {
            let value = client.call(&Call::Disable(Nothing {}))?;
            show(out, output, value, participation_text)
        }
        Command::Invite(arguments) => {
            let value = client.call(&Call::Invite(control::Invite {
                role: arguments.role.into(),
                label: arguments.label,
                minutes: Some(arguments.minutes),
            }))?;
            show(out, arguments.output, value, invitation_text)
        }
        Command::Join(arguments) => {
            let value = client.call(&Call::Join(control::Join {
                ticket: argument_or_input(arguments.ticket)?.trim().to_owned(),
                role: arguments.role.into(),
            }))?;
            show(out, arguments.output, value, |joining: control::Joining| {
                format!(
                    "Pairing with node {}. \"peers\" shows it when it is done.\n",
                    joining.node
                )
            })
        }
        Command::Peers(output) => {
            let value = client.call(&Call::Peers(Nothing {}))?;
            show(out, output, value, peers_text)
        }
        Command::Revoke(arguments) => {
            let value = client.call(&Call::Revoke(control::Revoke {
                node: arguments.node,
            }))?;
            show(out, arguments.output, value, |_: Nothing| {
                "Revoked.\n".to_owned()
            })
        }
        Command::Send(arguments) => {
            let value = client.call(&Call::Send(control::Send {
                to: arguments.to,
                body: argument_or_input(arguments.body)?,
            }))?;
            show(out, arguments.output, value, |sent: control::Sent| {
                format!("Message {} waits to be delivered.\n", sent.message_id)
            })
        }
        Command::Mailbox(arguments) => {
            let value = client.call(&Call::Mailbox(control::ReadMailbox {
                clear: arguments.clear,
                limit: Some(arguments.limit),
            }))?;
            show(out, arguments.output, value, messages_text)
        }
        Command::Watch => {
            client.call(&Call::Subscribe(Nothing {}))?;
            while let Some(event) = client.next_event()? {
                let line = control::event_line(&event.event, event.data);
                print(out, &line)?;
            }
            Ok(())
        }
        Command::Shutdown(output) => {
            let value = client.call(&Call::Shutdown(Nothing {}))?;
            show(out, output, value, |_: Nothing| "Stopping.\n".to_owned())
        }
    }
}

/// The argument itself, or the whole standard input if it is `-`.
fn argument_or_input(argument: String) -> Result<String, Failure> {
    if argument != "-" {
        return Ok(argument);
    }
    let mut text = String::new();
    // More than the daemon would take, so that it can say so.
    std::io::stdin()
        .lock()
        .take(control::MAX_LINE as u64)
        .read_to_string(&mut text)
        .map_err(|error| Failure::new(ShellCode::Internal, error))?;
    Ok(text)
}

fn show<T: DeserializeOwned>(
    out: &mut impl Write,
    output: OutputArgs,
    value: Value,
    text: impl FnOnce(T) -> String,
) -> Result<(), Failure> {
    if output.json {
        return print(out, &format!("{value:#}\n"));
    }
    let result = serde_json::from_value::<T>(value)
        .map_err(|error| Failure::new(ShellCode::Internal, error))?;
    print(out, &text(result))
}

fn print(out: &mut impl Write, text: &str) -> Result<(), Failure> {
    out.write_all(text.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|error| Failure::new(ShellCode::Internal, error))
}

/// A text another person chose, without anything a terminal would act on.
fn plain(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_control() && character != '\n' {
                '\u{fffd}'
            } else {
                character
            }
        })
        .collect()
}

fn listening_text(enabled: bool, listen: bool, listening: &[String]) -> String {
    if !enabled {
        "Participation is off.\n".to_owned()
    } else if !listen {
        "Participation is on, but the setting listen is off: no other node is reached.\n".to_owned()
    } else if listening.is_empty() {
        "Participation is on, but no network socket is open.\n".to_owned()
    } else {
        format!(
            "Participation is on. Listening on {}.\n",
            listening.join(", ")
        )
    }
}

fn participation_text(participation: control::Participation) -> String {
    listening_text(
        participation.enabled,
        participation.listen,
        &participation.listening,
    )
}

fn status_text(status: control::Status) -> String {
    let mut text = format!("Node {} ({})\n", status.node, status.fingerprint);
    text += &listening_text(status.enabled, status.listen, &status.listening);
    if let Some(code) = &status.bind_failure {
        text += &format!("The network socket could not be opened: {code}\n");
    }
    if !status.addresses.is_empty() {
        text += &format!("Peers are told: {}\n", status.addresses.join(", "));
    }
    if !status.relays.is_empty() {
        text += &format!("Relays in the settings: {}\n", status.relays.join(", "));
    }
    for peer in &status.peers {
        let link = match (peer.link, peer.path) {
            (control::Link::Connected, Some(control::Path::Direct)) => "connected directly",
            (control::Link::Connected, Some(control::Path::Relayed)) => "connected through a relay",
            (control::Link::Connected, _) => "connected",
            (control::Link::Connecting, _) => "connecting",
            (control::Link::Disconnected, _) => "not connected",
        };
        text += &format!(
            "  {} {} {}: {link}, {} waiting\n",
            peer.fingerprint,
            plain(&peer.label),
            if peer.trusted {
                "(trusted)"
            } else {
                "(not trusted)"
            },
            peer.outbox
        );
    }
    text += &format!("Mailbox: {} messages\n", status.mailbox);
    if status.mailbox_dropped > 0 {
        text += &format!(
            "The mailbox was full; {} messages were dropped.\n",
            status.mailbox_dropped
        );
    }
    if !status.unsaved.is_empty() {
        text += &format!("NOT SAVED: {}\n", status.unsaved.join(", "));
    }
    text
}

fn invitation_text(invitation: control::Invitation) -> String {
    let mut text = format!("{}\n", invitation.ticket);
    if invitation.addresses == 0 {
        text +=
            "This node has no address to put into the ticket, so the other one cannot find it.\n";
    }
    text
}

fn peers_text(peers: control::Peers) -> String {
    if peers.peers.is_empty() {
        return "No other node is known.\n".to_owned();
    }
    let mut text = String::new();
    for peer in &peers.peers {
        text += &format!("{} {} {}", peer.node, peer.role, plain(&peer.label));
        if let Some(code) = &peer.short_code {
            text += &format!(" code {code}");
        }
        if peer.revoked_at.is_some() {
            text += " REVOKED";
        }
        text.push('\n');
    }
    text
}

fn messages_text(messages: control::Messages) -> String {
    let mut text = String::new();
    for message in &messages.messages {
        text += &format!(
            "{} {} {}\n{}\n\n",
            message.from,
            message.sent_at,
            message.id,
            plain(&message.body)
        );
    }
    text += &format!("{} more messages.\n", messages.remaining);
    text
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn the_command_line_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn the_daemon_takes_its_options() {
        let cli = Cli::try_parse_from([
            "tur-networkd",
            "run",
            "--state-dir",
            "/s",
            "--control",
            "/c/control.sock",
            "--bind",
            "127.0.0.1:0",
            "--relay-ca",
            "/r.pem",
            "--allow-loopback",
        ])
        .expect("understood");
        assert_eq!(cli.control, Some(PathBuf::from("/c/control.sock")));
        let Command::Run(arguments) = cli.command else {
            panic!("another command");
        };
        assert_eq!(arguments.state_dir, Some(PathBuf::from("/s")));
        assert_eq!(arguments.bind, "127.0.0.1:0".parse().ok());
        assert_eq!(arguments.relay_ca, Some(PathBuf::from("/r.pem")));
        assert!(arguments.allow_loopback);
        assert!(!arguments.allow_root);
        assert!(!arguments.verbose_ids);
    }

    #[test]
    fn wrong_command_lines_are_refused() {
        for arguments in [
            vec!["tur-networkd"],
            vec!["tur-networkd", "run", "--bind", "nowhere"],
            vec!["tur-networkd", "invite"],
            vec!["tur-networkd", "invite", "--role", "peer", "--minutes", "0"],
            vec!["tur-networkd", "mailbox", "--limit", "1001"],
        ] {
            assert!(Cli::try_parse_from(&arguments).is_err(), "{arguments:?}");
        }
    }

    /// With every feature this crate has, too.
    #[test]
    fn no_option_switches_the_check_of_certificates_off() {
        let command = Cli::command();
        let run = command.find_subcommand("run").expect("there is run");
        for argument in run.get_arguments() {
            let name = argument.get_id().as_str();
            for word in ["insecure", "testing", "verify", "relay_only"] {
                assert!(!name.contains(word), "{name}");
            }
        }
    }

    #[test]
    fn text_of_others_cannot_control_the_terminal() {
        assert_eq!(plain("a\u{1b}[2Jb\nc"), "a\u{fffd}[2Jb\nc");
    }
}
