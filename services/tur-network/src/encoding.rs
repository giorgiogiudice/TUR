// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Text forms of bytes: lowercase hexadecimal and lowercase base32.
//!
//! The base32 alphabet is that of RFC 4648 section 6 in lower case, without
//! padding. Both decoders are strict: one sequence of bytes has exactly one
//! text form. Upper case, padding, a length no encoder produces and leftover
//! bits that are not zero are all refused, so that two different texts can
//! never name the same node.

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
const BASE32_DIGITS: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// The bytes as lowercase hexadecimal.
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        text.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
    }
    text
}

/// The `N` bytes that lowercase hexadecimal `text` stands for. `None` if the
/// text has another length or any character that is not a lowercase digit.
///
/// Nothing is copied to the heap, so a secret can be decoded with it.
pub fn hex_decode_array<const N: usize>(text: &str) -> Option<[u8; N]> {
    let digits = text.as_bytes();
    if digits.len() != N * 2 {
        return None;
    }
    let mut bytes = [0u8; N];
    for (slot, pair) in bytes.iter_mut().zip(digits.chunks(2)) {
        let high = hex_value(pair[0])?;
        let low = hex_value(pair[1])?;
        *slot = (high << 4) | low;
    }
    Some(bytes)
}

/// The bytes that lowercase hexadecimal `text` stands for. `None` if the
/// length is odd or any character is not a lowercase digit.
pub fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    if digits.len() & 1 == 1 {
        return None;
    }
    let mut bytes: Vec<u8> = Vec::with_capacity(digits.len() / 2);
    for pair in digits.chunks(2) {
        let high = hex_value(pair[0])?;
        let low = hex_value(pair[1])?;
        bytes.push((high << 4) | low);
    }
    Some(bytes)
}

fn hex_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    }
}

/// The bytes as lowercase base32 without padding.
pub fn base32_encode(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 8 / 5 + 1);
    // The `bits` low bits of `buffer` are still to be written; fewer than
    // five between two bytes.
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for &byte in bytes {
        buffer = (buffer << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            text.push(base32_digit(buffer >> bits));
        }
        buffer &= (1u32 << bits) - 1;
    }
    if bits > 0 {
        text.push(base32_digit(buffer << (5 - bits)));
    }
    text
}

/// The bytes that lowercase base32 `text` stands for. `None` for anything
/// [`base32_encode`] does not produce.
pub fn base32_decode(text: &str) -> Option<Vec<u8>> {
    // A last group of 1, 3 or 6 characters stands for no number of bytes.
    if matches!(text.len() % 8, 1 | 3 | 6) {
        return None;
    }
    let mut bytes: Vec<u8> = Vec::with_capacity(text.len() * 5 / 8);
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for &digit in text.as_bytes() {
        buffer = (buffer << 5) | base32_value(digit)?;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push(((buffer >> bits) & 0xff) as u8);
        }
        buffer &= (1u32 << bits) - 1;
    }
    // What is left over must be the zeros the encoder adds.
    if buffer == 0 { Some(bytes) } else { None }
}

/// The digit for the five low bits of `value`.
fn base32_digit(value: u32) -> char {
    char::from(BASE32_DIGITS[(value & 31) as usize])
}

fn base32_value(digit: u8) -> Option<u32> {
    match digit {
        b'a'..=b'z' => Some(u32::from(digit - b'a')),
        b'2'..=b'7' => Some(u32::from(digit - b'2') + 26),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 4648 section 10, in lower case and without the padding.
    const BASE32_VECTORS: [(&str, &str); 7] = [
        ("", ""),
        ("f", "my"),
        ("fo", "mzxq"),
        ("foo", "mzxw6"),
        ("foob", "mzxw6yq"),
        ("fooba", "mzxw6ytb"),
        ("foobar", "mzxw6ytboi"),
    ];

    /// RFC 4648 section 10, in lower case.
    const HEX_VECTORS: [(&str, &str); 4] = [
        ("", ""),
        ("f", "66"),
        ("foo", "666f6f"),
        ("foobar", "666f6f626172"),
    ];

    #[test]
    fn base32_matches_the_rfc() {
        for (plain, encoded) in BASE32_VECTORS {
            assert_eq!(base32_encode(plain.as_bytes()), encoded);
            assert_eq!(base32_decode(encoded), Some(plain.as_bytes().to_vec()));
        }
    }

    #[test]
    fn hex_matches_the_rfc() {
        for (plain, encoded) in HEX_VECTORS {
            assert_eq!(hex_encode(plain.as_bytes()), encoded);
            assert_eq!(hex_decode(encoded), Some(plain.as_bytes().to_vec()));
        }
    }

    #[test]
    fn every_length_and_byte_survives_a_round_trip() {
        let all: Vec<u8> = (0..=255).collect();
        for length in 0..=all.len() {
            let bytes = &all[all.len() - length..];
            assert_eq!(base32_decode(&base32_encode(bytes)).as_deref(), Some(bytes));
            assert_eq!(hex_decode(&hex_encode(bytes)).as_deref(), Some(bytes));
        }
    }

    #[test]
    fn base32_refuses_every_other_spelling() {
        // Upper case, padding, characters outside the alphabet.
        for text in ["MY", "my======", "m1", "m8", "m ", "mzxw6\n", "é"] {
            assert_eq!(base32_decode(text), None, "{text:?}");
        }
        // Lengths no encoder produces.
        for text in ["a", "aaa", "aaaaaa", "aaaaaaaaa"] {
            assert_eq!(base32_decode(text), None, "{text:?}");
        }
        // "my" with one of the unused bits set.
        assert_eq!(base32_decode("mz"), None);
    }

    #[test]
    fn hex_refuses_every_other_spelling() {
        for text in ["6", "6F", "0x", "6 ", "g0", "é"] {
            assert_eq!(hex_decode(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_fixed_length_is_exact() {
        assert_eq!(hex_decode_array::<2>("0aff"), Some([0x0a, 0xff]));
        assert_eq!(hex_decode_array::<2>("0a"), None);
        assert_eq!(hex_decode_array::<2>("0aff00"), None);
        assert_eq!(hex_decode_array::<2>("0aFF"), None);
    }
}
