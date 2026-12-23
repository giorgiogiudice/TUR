// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What goes over a stream between two nodes: frames, the names of the
//! protocols and the exchange that opens a stream.
//!
//! A frame is a four-byte big-endian length and a body of that length, in JSON.
//! The first frame of the node that opens a stream is [`Open`]; the other
//! node answers with [`OpenReply`]. What follows belongs to the protocol.
//!
//! One kind of frame has no JSON in it: the bytes of a blob, which follow the
//! frame that announces them ([`crate::exchange::BlobReply::Have`]). As JSON
//! they would be a third longer. A frame is opaque to the frame layer, and
//! which kind is due is always known from the frames before it.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::codes::{NetworkCode, NetworkError};
use crate::files::place;

/// The version of [`Open`] and [`OpenReply`].
pub const OPEN_VERSION: u32 = 1;

/// The largest body of a frame, in bytes.
pub const MAX_FRAME: usize = 1024 * 1024;

/// The bytes before each body.
const HEADER: usize = 4;

/// The most a decoder holds: two of the largest frames.
const MAX_BUFFER: usize = 2 * (HEADER + MAX_FRAME);

string_enum! {
    /// The protocols of this version.
    pub enum Protocol {
        /// Pairing.
        Pair => "tur/pair/1",
        /// Messages and their acknowledgements.
        Message => "tur/msg/1",
        /// Asking whether the other node answers.
        Ping => "tur/ping/1",
        /// Signed address records.
        Address => "tur/addr/1",
        /// Fetching blobs.
        Blob => "tur/blob/1",
        /// Signed records of sites.
        Site => "tur/site/1",
        /// Hosting: keeping copies of sites for their publisher.
        Host => "tur/host/1",
        /// Tells the other nodes of the same person which node was revoked.
        Revoke => "tur/revoke/1",
        /// Read keys of sealed sites.
        Key => "tur/key/1",
    }
}

/// The name of the pairing protocol.
pub const PROTOCOL_PAIR: &str = Protocol::Pair.as_str();

/// The name of the message protocol.
pub const PROTOCOL_MESSAGE: &str = Protocol::Message.as_str();

/// The name of the ping protocol.
pub const PROTOCOL_PING: &str = Protocol::Ping.as_str();

/// The name of the protocol for address records.
pub const PROTOCOL_ADDRESS: &str = Protocol::Address.as_str();

/// The name of the protocol for fetching blobs.
pub const PROTOCOL_BLOB: &str = Protocol::Blob.as_str();

/// The name of the protocol for records of sites.
pub const PROTOCOL_SITE: &str = Protocol::Site.as_str();

/// The name of the hosting protocol.
pub const PROTOCOL_HOST: &str = Protocol::Host.as_str();

/// The name of the protocol for revocations.
pub const PROTOCOL_REVOKE: &str = Protocol::Revoke.as_str();

/// The name of the protocol for read keys.
pub const PROTOCOL_KEY: &str = Protocol::Key.as_str();

/// The first frame of a stream, from the node that opens it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Open {
    /// The version, [`OPEN_VERSION`].
    pub v: u32,
    /// The name of the protocol.
    pub protocol: String,
}

impl Open {
    /// The frame that opens this protocol.
    pub fn new(protocol: Protocol) -> Open {
        Open {
            v: OPEN_VERSION,
            protocol: protocol.as_str().to_owned(),
        }
    }
}

/// The answer to [`Open`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenReply {
    /// The version, [`OPEN_VERSION`].
    pub v: u32,
    /// Whether the stream is accepted.
    pub ok: bool,
    /// For a refusal, always [`NetworkCode::PeerRefused`]: why is not told.
    pub code: Option<String>,
}

impl OpenReply {
    /// The stream is accepted.
    pub fn accepted() -> OpenReply {
        OpenReply {
            v: OPEN_VERSION,
            ok: true,
            code: None,
        }
    }

    /// The stream is refused.
    pub fn refused() -> OpenReply {
        OpenReply {
            v: OPEN_VERSION,
            ok: false,
            code: Some(NetworkCode::PeerRefused.as_str().to_owned()),
        }
    }
}

/// Asks whether the other node answers. It sends the same frame back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ping {
    /// The version, 1.
    pub v: u32,
    /// Any number, to tell one answer from another.
    pub nonce: u64,
}

/// The JSON body for a value.
///
/// # Errors
///
/// [`NetworkCode::FrameInvalid`] if it cannot be expressed as JSON, which no
/// type of this crate causes. [`NetworkCode::FrameTooLarge`] if it is above
/// [`MAX_FRAME`].
pub fn encode_body<T: Serialize>(value: &T) -> Result<Vec<u8>, NetworkError> {
    let body = serde_json::to_vec(value).map_err(|error| {
        NetworkError::new(
            NetworkCode::FrameInvalid,
            format!("a frame cannot be written as JSON{}", place(&error)),
        )
    })?;
    check_length(body.len())?;
    Ok(body)
}

/// Parses the body of a frame strictly.
///
/// # Errors
///
/// [`NetworkCode::FrameInvalid`]. The detail does not quote the body.
pub fn decode_body<T: DeserializeOwned>(body: &[u8]) -> Result<T, NetworkError> {
    serde_json::from_slice(body).map_err(|error| {
        NetworkError::new(
            NetworkCode::FrameInvalid,
            format!("the body of a frame is not as expected{}", place(&error)),
        )
    })
}

/// The bytes of a frame with this body.
///
/// # Errors
///
/// [`NetworkCode::FrameEmpty`] or [`NetworkCode::FrameTooLarge`].
pub fn encode_frame(body: &[u8]) -> Result<Vec<u8>, NetworkError> {
    check_length(body.len())?;
    // Checked above to be far below the limit of the type.
    let length = body.len() as u32;
    let mut frame: Vec<u8> = Vec::with_capacity(HEADER + body.len());
    frame.extend_from_slice(&length.to_be_bytes());
    frame.extend_from_slice(body);
    Ok(frame)
}

fn check_length(length: usize) -> Result<(), NetworkError> {
    if length == 0 {
        return Err(NetworkError::new(
            NetworkCode::FrameEmpty,
            "a frame has a length of zero",
        ));
    }
    if length > MAX_FRAME {
        return Err(NetworkError::new(
            NetworkCode::FrameTooLarge,
            format!("a frame has {length} bytes, the limit is {MAX_FRAME}"),
        ));
    }
    Ok(())
}

/// Takes frames out of the bytes of a stream as they arrive.
///
/// After every [`FrameDecoder::push`], take frames with
/// [`FrameDecoder::next_frame`] until there is none. After an error the
/// stream has no meaning any more and must be closed; the decoder then
/// repeats the error.
#[derive(Debug, Clone, Default)]
pub struct FrameDecoder {
    buffer: Vec<u8>,
    failed: Option<NetworkError>,
}

impl FrameDecoder {
    /// A decoder at the beginning of a stream.
    pub fn new() -> FrameDecoder {
        FrameDecoder::default()
    }

    /// Adds bytes that arrived.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::FrameTooLarge`] if more than two of the largest frames
    /// would be held. That does not happen when the frames are taken out
    /// after every call and at most [`MAX_FRAME`] bytes are added at once.
    pub fn push(&mut self, bytes: &[u8]) -> Result<(), NetworkError> {
        if let Some(error) = &self.failed {
            return Err(error.clone());
        }
        if self.buffer.len().saturating_add(bytes.len()) > MAX_BUFFER {
            return Err(self.fail(NetworkError::new(
                NetworkCode::FrameTooLarge,
                format!("more than {MAX_BUFFER} bytes wait to be decoded"),
            )));
        }
        self.buffer.extend_from_slice(bytes);
        Ok(())
    }

    /// The body of the next complete frame, or `None` until more bytes come.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::FrameEmpty`] or [`NetworkCode::FrameTooLarge`], as soon
    /// as the length is known.
    pub fn next_frame(&mut self) -> Result<Option<Vec<u8>>, NetworkError> {
        if let Some(error) = &self.failed {
            return Err(error.clone());
        }
        let Some(header) = self.buffer.first_chunk::<HEADER>() else {
            return Ok(None);
        };
        let length = u32::from_be_bytes(*header) as usize;
        if let Err(error) = check_length(length) {
            return Err(self.fail(error));
        }
        let end = HEADER + length;
        if self.buffer.len() < end {
            return Ok(None);
        }
        let body = self.buffer[HEADER..end].to_vec();
        self.buffer.drain(..end);
        Ok(Some(body))
    }

    fn fail(&mut self, error: NetworkError) -> NetworkError {
        self.buffer = Vec::new();
        self.failed = Some(error.clone());
        error
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drain(decoder: &mut FrameDecoder) -> Vec<Vec<u8>> {
        let mut bodies: Vec<Vec<u8>> = Vec::new();
        while let Some(body) = decoder.next_frame().expect("valid frames") {
            bodies.push(body);
        }
        bodies
    }

    #[test]
    fn frames_survive_every_split() {
        let bodies: Vec<Vec<u8>> = vec![b"1".to_vec(), b"{\"a\":2}".to_vec(), vec![b' '; 300]];
        let mut bytes: Vec<u8> = Vec::new();
        for body in &bodies {
            bytes.extend_from_slice(&encode_frame(body).expect("encoded"));
        }
        for position in 0..=bytes.len() {
            let mut decoder = FrameDecoder::new();
            let (first, second) = bytes.split_at(position);
            decoder.push(first).expect("held");
            let mut decoded = drain(&mut decoder);
            decoder.push(second).expect("held");
            decoded.extend(drain(&mut decoder));
            assert_eq!(decoded, bodies, "split at {position}");
        }
        // One byte at a time.
        let mut decoder = FrameDecoder::new();
        let mut decoded: Vec<Vec<u8>> = Vec::new();
        for &byte in &bytes {
            decoder.push(&[byte]).expect("held");
            decoded.extend(drain(&mut decoder));
        }
        assert_eq!(decoded, bodies);
    }

    #[test]
    fn the_length_is_checked_before_the_body_arrives() {
        let too_large = (MAX_FRAME as u32 + 1).to_be_bytes();
        let cases = [
            ([0u8; 4], NetworkCode::FrameEmpty),
            (too_large, NetworkCode::FrameTooLarge),
            ([0xff; 4], NetworkCode::FrameTooLarge),
        ];
        for (header, expected) in cases {
            let mut decoder = FrameDecoder::new();
            decoder.push(&header).expect("held");
            let error = decoder.next_frame().expect_err("refused");
            assert_eq!(error.code, expected);
            // And the decoder does not go on.
            assert!(decoder.push(b"x").is_err());
            assert!(decoder.next_frame().is_err());
        }
    }

    #[test]
    fn the_largest_frame_fits_and_a_larger_one_does_not() {
        let body = vec![b'x'; MAX_FRAME];
        let frame = encode_frame(&body).expect("encoded");
        let mut decoder = FrameDecoder::new();
        decoder.push(&frame).expect("held");
        assert_eq!(decoder.next_frame(), Ok(Some(body)));

        let error = encode_frame(&vec![b'x'; MAX_FRAME + 1]).expect_err("refused");
        assert_eq!(error.code, NetworkCode::FrameTooLarge);
        let error = encode_frame(b"").expect_err("refused");
        assert_eq!(error.code, NetworkCode::FrameEmpty);
    }

    #[test]
    fn the_decoder_holds_a_limited_amount() {
        let mut decoder = FrameDecoder::new();
        let chunk = vec![1u8; MAX_BUFFER];
        decoder.push(&chunk).expect("held");
        let error = decoder.push(b"x").expect_err("too much");
        assert_eq!(error.code, NetworkCode::FrameTooLarge);
    }

    #[test]
    fn the_opening_exchange_has_a_fixed_form() {
        let body = encode_body(&Open::new(Protocol::Message)).expect("encoded");
        assert_eq!(body, b"{\"v\":1,\"protocol\":\"tur/msg/1\"}");
        let body = encode_body(&OpenReply::accepted()).expect("encoded");
        assert_eq!(body, b"{\"v\":1,\"ok\":true,\"code\":null}");
        let reply: OpenReply = decode_body(&body).expect("decoded");
        assert_eq!(reply, OpenReply::accepted());
        let body = encode_body(&OpenReply::refused()).expect("encoded");
        assert_eq!(
            body,
            b"{\"v\":1,\"ok\":false,\"code\":\"TUR-NETWORK-PEER-008\"}"
        );
        let more = b"{\"v\":1,\"protocol\":\"tur/msg/1\",\"more\":1}";
        let error = decode_body::<Open>(more).expect_err("refused");
        assert_eq!(error.code, NetworkCode::FrameInvalid);
    }

    #[test]
    fn protocol_names_are_as_agreed() {
        assert_eq!(PROTOCOL_PAIR, "tur/pair/1");
        assert_eq!(PROTOCOL_MESSAGE, "tur/msg/1");
        assert_eq!(PROTOCOL_PING, "tur/ping/1");
        assert_eq!(PROTOCOL_ADDRESS, "tur/addr/1");
        assert_eq!(PROTOCOL_REVOKE, "tur/revoke/1");
        assert_eq!(PROTOCOL_KEY, "tur/key/1");
        assert_eq!(Protocol::from_text("tur/msg/2"), None);
    }
}
