//! Maps as text, to paste into a chat.
//!
//! `TFM1-` followed by unpadded base64url of the zlib-compressed postcard encoding of a
//! [`MapDef`]. The digit goes up when that encoding changes, so that old texts are recognised.

use super::validate::{MapError, limits, validate};
use crate::protocol::{MapDef, decode, encode};
use std::fmt;

const PREFIX: &str = "TFM1-";
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShareError {
    /// Not the text of a map at all.
    NotAMap,
    /// From another version of the game.
    OtherVersion,
    /// Something is missing or changed.
    Damaged,
    /// Fine as a text, but the map breaks the rules.
    Invalid(MapError),
}

impl fmt::Display for ShareError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NotAMap => f.write_str("this is not a map code"),
            Self::OtherVersion => f.write_str("this map is for another version of the game"),
            Self::Damaged => f.write_str("the map code is incomplete or damaged"),
            Self::Invalid(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for ShareError {}

/// Any map, finished or not.
pub fn encode_share(def: &MapDef) -> String {
    PREFIX.to_string() + &to_base64(&miniz_oxide::deflate::compress_to_vec_zlib(&encode(def), 9))
}

/// Whitespace is ignored. Returns only maps that pass [`validate`].
pub fn decode_share(text: &str) -> Result<MapDef, ShareError> {
    let def = unpack(text, limits::ENCODED_BYTES)?;
    validate(&def).map_err(ShareError::Invalid)?;
    Ok(def)
}

/// Room for drafts beyond the limit for finished maps.
const DRAFT_BYTES: usize = limits::ENCODED_BYTES * 8;

/// Like [`decode_share`], but for unfinished maps that may break any rule, down to numbers that
/// are none. Only for the editor to clean up; nothing else can cope with those.
pub fn decode_draft(text: &str) -> Result<MapDef, ShareError> {
    unpack(text, DRAFT_BYTES)
}

/// `limit` is on the bytes of the encoded map.
fn unpack(text: &str, limit: usize) -> Result<MapDef, ShareError> {
    // Enough for the largest map, even if it cannot be compressed.
    let text: String = text.chars().filter(|c| !c.is_whitespace()).take(limit * 2).collect();
    let Some(body) = text.strip_prefix(PREFIX) else {
        let foreign = text.starts_with("TFM") && text.contains('-');
        return Err(if foreign { ShareError::OtherVersion } else { ShareError::NotAMap });
    };
    let bytes = from_base64(body).ok_or(ShareError::Damaged)?;
    let bytes = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&bytes, limit)
        .map_err(|_| ShareError::Damaged)?;
    decode(&bytes).map_err(|_| ShareError::Damaged)
}

/// Unpadded base64url.
pub fn to_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 3);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |n, &b| n << 8 | b as u32) << (8 * (3 - chunk.len()));
        for i in 0..=chunk.len() {
            out.push(ALPHABET[(n >> (18 - 6 * i)) as usize & 63] as char);
        }
    }
    out
}

pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for chunk in text.as_bytes().chunks(4) {
        if chunk.len() == 1 {
            return None;
        }
        let mut n = 0u32;
        for c in chunk {
            let digit = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'-' => 62,
                b'_' => 63,
                _ => return None,
            };
            n = n << 6 | digit as u32;
        }
        n <<= 6 * (4 - chunk.len());
        out.extend(&n.to_be_bytes()[1..chunk.len()]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trip() {
        for n in 0..70u8 {
            let bytes: Vec<u8> = (0..n).map(|i| i.wrapping_mul(97) ^ n).collect();
            assert_eq!(from_base64(&to_base64(&bytes)), Some(bytes));
        }
        assert_eq!(to_base64(b"\xfb\xff"), "-_8");
        assert_eq!(from_base64("A"), None);
        assert_eq!(from_base64("AB+="), None);
    }

    #[test]
    fn maps_survive_being_shared() {
        for map in crate::maps::all() {
            let text = encode_share(&map);
            println!("{}: {} characters", map.name, text.len());
            assert!(text.len() < 4000);
            assert_eq!(decode_share(&text), Ok(map));
            // As mail programs do.
            let wrapped = format!("  {}\n{}\n", &text[..50], &text[50..]);
            assert!(decode_share(&wrapped).is_ok());
        }
    }

    #[test]
    fn damaged_codes_are_refused() {
        let text = encode_share(&crate::maps::all().remove(0));
        assert_eq!(decode_share("hello"), Err(ShareError::NotAMap));
        assert_eq!(decode_share(&text.replacen('1', "2", 1)), Err(ShareError::OtherVersion));
        assert_eq!(decode_share(&text[..text.len() - 9]), Err(ShareError::Damaged));
        for i in (5..text.len()).step_by(7) {
            let mut bytes = text.clone().into_bytes();
            bytes[i] = if bytes[i] == b'x' { b'y' } else { b'x' };
            assert!(decode_share(&String::from_utf8(bytes).unwrap()).is_err());
        }
        // A bomb: a lot from very little.
        let zeros = miniz_oxide::deflate::compress_to_vec_zlib(&vec![0; 10_000_000], 9);
        let bomb = PREFIX.to_string() + &to_base64(&zeros);
        assert_eq!(decode_share(&bomb), Err(ShareError::Damaged));
        let empty = encode_share(&MapDef::default());
        assert!(matches!(decode_share(&empty), Err(ShareError::Invalid(_))));
        assert_eq!(decode_draft(&empty), Ok(MapDef::default()));
        assert_eq!(decode_draft(&bomb), Err(ShareError::Damaged));
    }
}
