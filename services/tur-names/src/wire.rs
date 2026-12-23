// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What witnesses and followers say to each other.
//!
//! How a message travels is not decided here. Whoever carries it proves to
//! the receiver which node it is from; blocks, votes, statements and
//! operations are signed as well.
//!
//! ```json
//! {"v":1,"ledger":"<64 hex>","message":{"vote":{…}}}
//! ```
//!
//! Everything received has a limit: [`MAX_MESSAGE`] bytes in all, and what
//! each part allows.

use serde::{Deserialize, Serialize};

use crate::block::{CertifiedBlock, SignedBlock, SignedHead, SignedVote};
use crate::chain::MAX_BLOCKS;
use crate::codes::{NamesCode, NamesError};
use crate::ids::{BlockId, LedgerId, OpId};
use crate::op::SignedOperation;

/// The name of the protocol on a connection.
pub const PROTOCOL: &str = "tur/ledger/1";

/// The version of a message.
pub const MESSAGE_VERSION: u32 = 1;

/// The longest message, in bytes.
pub const MAX_MESSAGE: usize = 1024 * 1024;

/// One message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Message {
    /// A block, from its leader or passed on. Between witnesses.
    Proposal {
        /// The block.
        block: SignedBlock,
    },
    /// A vote, from its witness or passed on. Between witnesses.
    Vote {
        /// The vote.
        vote: SignedVote,
    },
    /// A request for blocks. The answer is [`Message::Blocks`] and
    /// [`Message::Head`]. From anybody.
    GetBlocks {
        /// The height of the last final block the asker has.
        after: u64,
        /// The end of the longest notarized chain the asker has. If the other
        /// side has the same, it sends no blocks.
        tip: BlockId,
    },
    /// Notarized blocks with their votes, each after its parent.
    Blocks {
        /// At most [`MAX_BLOCKS`].
        blocks: Vec<CertifiedBlock>,
        /// Whether there are more after them.
        more: bool,
    },
    /// An operation that is to be recorded. From anybody.
    Submit {
        /// The operation.
        operation: SignedOperation,
    },
    /// What a witness did with an operation. It proves nothing.
    SubmitResult {
        /// The operation.
        operation: OpId,
        /// Why it was refused. None if it waits for a block now.
        refused: Option<NamesCode>,
    },
    /// How far a witness is.
    Head {
        /// The statement.
        head: SignedHead,
    },
}

#[derive(Serialize)]
struct PacketRef<'a> {
    v: u32,
    ledger: LedgerId,
    message: &'a Message,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Packet {
    v: u32,
    ledger: LedgerId,
    message: Message,
}

fn invalid(detail: impl Into<String>) -> NamesError {
    NamesError::new(NamesCode::MessageInvalid, detail)
}

/// The bytes of a message.
///
/// # Errors
///
/// [`NamesCode::MessageInvalid`] if it is too long.
pub fn encode(ledger: LedgerId, message: &Message) -> Result<Vec<u8>, NamesError> {
    let packet = PacketRef {
        v: MESSAGE_VERSION,
        ledger,
        message,
    };
    let bytes = serde_json::to_vec(&packet).map_err(|_| invalid("not expressible as JSON"))?;
    if bytes.len() > MAX_MESSAGE {
        return Err(invalid(format!("{} bytes are too many", bytes.len())));
    }
    Ok(bytes)
}

/// Reads a message about a ledger. Nothing in it is verified yet.
///
/// # Errors
///
/// [`NamesCode::MessageInvalid`].
pub fn decode(ledger: LedgerId, bytes: &[u8]) -> Result<Message, NamesError> {
    if bytes.len() > MAX_MESSAGE {
        return Err(invalid(format!("{} bytes are too many", bytes.len())));
    }
    let packet: Packet = serde_json::from_slice(bytes).map_err(|error| {
        invalid(format!(
            "not of the expected form (line {}, column {})",
            error.line(),
            error.column()
        ))
    })?;
    if packet.v != MESSAGE_VERSION {
        return Err(invalid(format!("version {} is not known", packet.v)));
    }
    if packet.ledger != ledger {
        return Err(invalid("it is about another ledger"));
    }
    if let Message::Blocks { blocks, .. } = &packet.message
        && blocks.len() > MAX_BLOCKS
    {
        return Err(invalid(format!("{} blocks are too many", blocks.len())));
    }
    Ok(packet.message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::Head;
    use crate::testing::{genesis, witness};

    fn head(ledger: LedgerId) -> SignedHead {
        let head = Head {
            v: 1,
            ledger,
            at: 5000,
            final_height: 0,
            final_block: ledger.genesis_block(),
            tip_height: 0,
            tip: ledger.genesis_block(),
        };
        SignedHead::sign(&witness(0), &head).expect("signed")
    }

    #[test]
    fn a_message_survives_the_journey() {
        let ledger = genesis(4).ledger();
        let vote = SignedVote::sign(&witness(1), ledger, 5, ledger.genesis_block());
        for message in [
            Message::Vote {
                vote: vote.expect("signed"),
            },
            Message::GetBlocks {
                after: 3,
                tip: ledger.genesis_block(),
            },
            Message::Blocks {
                blocks: Vec::new(),
                more: true,
            },
            Message::SubmitResult {
                operation: OpId::from_bytes([1; 32]),
                refused: Some(NamesCode::NameTaken),
            },
            Message::Head { head: head(ledger) },
        ] {
            let bytes = encode(ledger, &message).expect("encoded");
            assert_eq!(decode(ledger, &bytes), Ok(message));
        }
    }

    #[test]
    fn other_versions_ledgers_and_forms_are_refused() {
        let ledger = genesis(4).ledger();
        let message = Message::Head { head: head(ledger) };
        let good = encode(ledger, &message).expect("encoded");
        let good = String::from_utf8(good).expect("text");
        assert!(decode(LedgerId::from_bytes([1; 32]), good.as_bytes()).is_err());
        for bad in [
            good.replacen("\"v\":1", "\"v\":2", 1),
            good.replacen("\"v\":1", "\"v\":1,\"more\":1", 1),
            good.replacen("\"head\"", "\"tail\"", 1),
            format!("{good}x"),
            String::new(),
            " ".repeat(MAX_MESSAGE + 1),
        ] {
            let error = decode(ledger, bad.as_bytes()).expect_err("refused");
            assert_eq!(error.code, NamesCode::MessageInvalid);
        }
    }
}
