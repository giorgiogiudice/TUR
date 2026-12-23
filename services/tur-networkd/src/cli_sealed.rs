// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The command line for sealed sites: who can read them, their keys, and the
//! two settings about them.
//!
//! What cannot be undone needs `--yes`. Without it the daemon refuses, and its
//! answer says what would have happened.

use std::io::{BufRead, IsTerminal, Read, Write};
use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use tur_network::settings::HostingSealed;

use crate::cli::{OutputArgs, SiteArgs, absolute, operation, show};
use crate::client::Client;
use crate::control::{self, Call, Nothing};
use crate::errors::{Failure, ShellCode};

/// The commands under `site read-key`.
#[derive(Debug, Subcommand)]
pub enum ReadKeyCommand {
    /// Print the read key of a sealed site that can be read here. Whoever has
    /// it can read every version of its epoch for ever: write it down, and send
    /// it to nobody over a way that others can read. A later epoch has another
    /// key, which has to be printed again
    Show(SiteArgs),
    /// Take a read key that was printed on another computer. It is read as one
    /// line from the standard input, because every user of this computer can see
    /// the arguments of a program. A version of the site has to be known here
    /// already
    Take(TakeKeyArgs),
}

/// The commands under `settings`.
#[derive(Debug, Subcommand)]
pub enum SettingsCommand {
    /// Show the settings about sealed sites
    Show(OutputArgs),
    /// Change a setting about sealed sites
    Set(SettingsSetArgs),
}

/// The settings that can be changed here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SettingName {
    /// Ask for the read keys of sealed sites and keep them: true or false
    #[value(name = "sealed_keys")]
    SealedKeys,
    /// For whom sealed sites are hosted: nobody, own-nodes or everyone-allowed
    #[value(name = "hosting_sealed")]
    HostingSealed,
}

/// Options of `settings set`.
#[derive(Debug, Args)]
pub struct SettingsSetArgs {
    /// Which one
    #[arg(value_enum)]
    pub name: SettingName,
    /// For sealed_keys: true or false. For hosting_sealed: nobody, own-nodes or
    /// everyone-allowed
    pub value: String,
    /// Yes, delete the keys or the copies that the new value has no room for
    #[arg(long)]
    pub yes: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `site share`.
#[derive(Debug, Args)]
pub struct ShareArgs {
    /// The identifier of the site, or its name on this computer
    pub site: String,
    /// The identifier of the node that is to read it. It has to be trusted
    #[arg(long = "with", value_name = "NODE")]
    pub node: String,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `site unshare`.
#[derive(Debug, Args)]
pub struct UnshareArgs {
    /// The identifier of the site, or its name on this computer
    pub site: String,
    /// The identifier of the reader
    #[arg(long = "with", value_name = "NODE")]
    pub node: String,
    /// Yes, I know what the node keeps
    #[arg(long)]
    pub yes: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `site reseal`.
#[derive(Debug, Args)]
pub struct ResealArgs {
    /// The identifier of the site, or its name on this computer
    pub site: String,
    /// The directory with its files [default: that of the last version]
    #[arg(long, value_name = "DIR")]
    pub directory: Option<PathBuf>,
    /// Yes, store everything again and send it again to every node
    #[arg(long)]
    pub yes: bool,
    /// Return when it is done, and not when it has begun
    #[arg(long)]
    pub wait: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `site open`.
#[derive(Debug, Args)]
pub struct OpenArgs {
    /// The identifier of the site, or its name on this computer
    pub site: String,
    /// A directory that does not exist. Only you can enter it, and what is in
    /// it is not sealed any more
    #[arg(long = "to", value_name = "DIR")]
    pub directory: PathBuf,
    /// Return when it is done, and not when it has begun
    #[arg(long)]
    pub wait: bool,
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

/// Options of `site read-key take`.
#[derive(Debug, Args)]
pub struct TakeKeyArgs {
    /// How to print
    #[command(flatten)]
    pub output: OutputArgs,
}

pub(crate) fn share(
    arguments: ShareArgs,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let value = client.call(&Call::SiteShare(control::SiteShare {
        site: arguments.site,
        node: arguments.node,
    }))?;
    show(out, arguments.output, value, shared_text)
}

pub(crate) fn unshare(
    arguments: UnshareArgs,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let value = client.call(&Call::SiteUnshare(control::SiteUnshare {
        site: arguments.site,
        node: arguments.node,
        confirm: arguments.yes,
    }))?;
    show(
        out,
        arguments.output,
        value,
        |done: control::SiteUnshared| format!("{}\n", done.consequences),
    )
}

pub(crate) fn rotate(
    arguments: SiteArgs,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let value = client.call(&Call::SiteRotate(control::SiteName {
        site: arguments.site,
    }))?;
    show(out, arguments.output, value, rotated_text)
}

pub(crate) fn reseal(
    arguments: ResealArgs,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let directory = match &arguments.directory {
        Some(directory) => Some(absolute(directory)?),
        None => None,
    };
    let call = Call::SiteReseal(control::SiteReseal {
        site: arguments.site,
        directory,
        confirm: arguments.yes,
    });
    operation(&call, arguments.wait, arguments.output, client, out)
}

pub(crate) fn open(
    arguments: OpenArgs,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let call = Call::SiteOpen(control::SiteOpen {
        site: arguments.site,
        directory: absolute(&arguments.directory)?,
    });
    operation(&call, arguments.wait, arguments.output, client, out)
}

pub(crate) fn read_key(
    command: ReadKeyCommand,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    match command {
        ReadKeyCommand::Show(arguments) => {
            let value = client.call(&Call::SiteReadKey(control::SiteName {
                site: arguments.site,
            }))?;
            show(out, arguments.output, value, key_text)
        }
        ReadKeyCommand::Take(arguments) => {
            let call = Call::SiteReadKeyTake(control::TakeReadKey {
                text: line_of_input()?,
            });
            let value = client.call(&call)?;
            show(
                out,
                arguments.output,
                value,
                |taken: control::ReadKeyTaken| {
                    format!(
                        "The key for epoch {} of the site {} is here now.\n",
                        taken.epoch, taken.site
                    )
                },
            )
        }
    }
}

/// One line of the standard input, which holds a key.
fn line_of_input() -> Result<String, Failure> {
    let input = std::io::stdin().lock();
    if input.is_terminal() {
        // If this cannot be shown, the line can still be typed.
        let _ = writeln!(std::io::stderr(), "Type the read key, and then Enter:");
    }
    let mut text = String::new();
    // More than the daemon would take, so that it can say so.
    input
        .take(control::MAX_LINE as u64)
        .read_line(&mut text)
        .map_err(|error| Failure::new(ShellCode::Internal, error))?;
    Ok(text)
}

pub(crate) fn settings(
    command: SettingsCommand,
    client: &mut Client,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let (call, output) = match command {
        SettingsCommand::Show(output) => (Call::Settings(Nothing {}), output),
        SettingsCommand::Set(arguments) => {
            let output = arguments.output;
            (Call::SettingsSet(change(&arguments)?), output)
        }
    };
    let value = client.call(&call)?;
    show(out, output, value, settings_text)
}

/// The change that a person asks for.
fn change(arguments: &SettingsSetArgs) -> Result<control::SettingsSet, Failure> {
    let unknown = |values: &str| Failure::new(ShellCode::RequestInvalid, values);
    let mut change = control::SettingsSet {
        confirm: arguments.yes,
        ..control::SettingsSet::default()
    };
    match arguments.name {
        SettingName::SealedKeys => {
            let value = arguments.value.parse::<bool>();
            let value = value.map_err(|_| unknown("sealed_keys is true or false"))?;
            change.sealed_keys = Some(value);
        }
        SettingName::HostingSealed => {
            let value = HostingSealed::from_text(&arguments.value).ok_or_else(|| {
                unknown("hosting_sealed is nobody, own-nodes or everyone-allowed")
            })?;
            change.hosting_sealed = Some(value);
        }
    }
    Ok(change)
}

/// What a person sees after `site create --sealed`.
pub(crate) fn created_text(made: &control::SiteCreated) -> String {
    format!(
        "{}\nThe site is sealed, and stays it. Only this node can read it until you share it with \
         \"site share\". Whoever loses every read key has lost the site: when it is published, \
         \"site read-key show\" prints the key for a safe place.\n",
        made.site
    )
}

fn shared_text(shared: control::SiteShared) -> String {
    let mut text = format!(
        "Node {} is given the read key of this site when it is connected and asks. The person \
         there has to set sealed_keys to true and fetch the site.\n\
         A key is of no use without the files: a reader also needs the ability blob-fetch, here \
         or at a node that has a copy.",
        shared.node.fingerprint()
    );
    text += if shared.can_fetch {
        " It has it here.\n"
    } else {
        " IT DOES NOT HAVE IT HERE. See \"peer set\".\n"
    };
    text
}

fn rotated_text(rotated: control::SiteRotated) -> String {
    format!(
        "Version {} is published, and epoch {} begins with it. Files that did not change have \
         the keys they had: who could read them before still can. \"site reseal\" changes that.\n\
         A read key that was printed before does not open this version. Print the new one with \
         \"site read-key show\".\n",
        rotated.version, rotated.epoch
    )
}

fn key_text(key: control::ReadKeyText) -> String {
    format!(
        "{}\nThis is the key for epoch {} of the site {}. Whoever has it can read every version \
         of that epoch for ever. It does not open a later epoch: when \"site status\" shows \
         another epoch, print the key again. It is shown here and written nowhere.\n",
        key.text, key.epoch, key.site
    )
}

fn settings_text(settings: control::Settings) -> String {
    let mut text = format!(
        "sealed_keys: {}\nhosting_sealed: {}\n",
        settings.sealed_keys, settings.hosting_sealed
    );
    if let Some(consequences) = &settings.consequences {
        text += &format!("{consequences}\n");
    }
    text
}

/// What `site status` says about the keys of a sealed site.
pub(crate) fn status_text(sealed: &control::SealedStatus) -> String {
    let mut text = String::from("  sealed");
    if let Some(epoch) = sealed.epoch {
        text += &format!(", epoch {epoch}");
    }
    match (sealed.readable_version, &sealed.code) {
        (Some(version), _) => text += &format!("; version {version} can be read here\n"),
        (None, Some(code)) => text += &format!("; it cannot be read here: {code}\n"),
        (None, None) => text.push('\n'),
    }
    let Some(publishing) = &sealed.publishing else {
        return text;
    };
    if publishing.rotation_due {
        text += "  A NEW EPOCH IS DUE: it begins with the next version. Until then a reader who \
                 was taken away can read everything.\n";
    }
    for reader in &publishing.readers {
        let note = if reader.can_fetch {
            ""
        } else {
            ", without the ability blob-fetch here"
        };
        text += &format!(
            "  read by {} since {}{note}\n",
            reader.node.fingerprint(),
            reader.since
        );
    }
    for node in &publishing.own_nodes {
        text += &format!(
            "  read by your node {}, as every sealed site\n",
            node.fingerprint()
        );
    }
    if publishing.readers.is_empty() && publishing.own_nodes.is_empty() {
        text += "  no other node is given its keys\n";
    }
    text
}

#[cfg(test)]
mod tests {
    use tur_network::NodeId;

    use super::*;

    fn set(name: SettingName, value: &str) -> SettingsSetArgs {
        SettingsSetArgs {
            name,
            value: value.to_owned(),
            yes: false,
            output: OutputArgs { json: false },
        }
    }

    #[test]
    fn a_setting_is_changed_alone() {
        let keys = change(&set(SettingName::SealedKeys, "true")).expect("understood");
        assert_eq!(keys.sealed_keys, Some(true));
        assert_eq!(keys.hosting_sealed, None);
        assert!(!keys.confirm);
        let hosting = change(&set(SettingName::HostingSealed, "nobody")).expect("understood");
        assert_eq!(hosting.hosting_sealed, Some(HostingSealed::Nobody));
        assert_eq!(hosting.sealed_keys, None);
        for (name, value) in [
            (SettingName::SealedKeys, "own-nodes"),
            (SettingName::HostingSealed, "true"),
        ] {
            assert!(change(&set(name, value)).is_err(), "{value}");
        }
    }

    #[test]
    fn a_person_is_told_what_a_reader_needs_and_keeps() {
        let node = NodeId::from_bytes([1; 32]);
        let site = tur_network::SiteId::from_bytes([2; 32]);
        for (can_fetch, words) in [(true, "It has it here"), (false, "DOES NOT HAVE IT")] {
            let text = shared_text(control::SiteShared {
                site,
                node,
                can_fetch,
            });
            assert!(
                text.contains("blob-fetch") && text.contains(words),
                "{text}"
            );
        }
        let status = control::SealedStatus {
            epoch: Some(3),
            readable_version: None,
            code: Some("X".to_owned()),
            publishing: Some(control::SealedPublishing {
                epoch: 3,
                rotation_due: true,
                readers: vec![control::SealedReader {
                    node,
                    since: 5,
                    can_fetch: false,
                }],
                own_nodes: Vec::new(),
            }),
        };
        let text = status_text(&status);
        for words in ["epoch 3", "X", "A NEW EPOCH IS DUE", "without the ability"] {
            assert!(text.contains(words), "{words}: {text}");
        }
    }
}
