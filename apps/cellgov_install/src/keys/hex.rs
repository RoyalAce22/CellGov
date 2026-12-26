//! Decodes the hexadecimal formats accepted in key files.

use super::HexError;

/// Decode hex, tolerating `0x` prefixes, whitespace, and the
/// separators C arrays and copied tables carry (`, : - _ { } ; " '`).
///
/// # Errors
///
/// [`HexError`] for a stray character or an odd digit count.
pub fn decode_hex(text: &str) -> Result<Vec<u8>, HexError> {
    let mut digits: Vec<u8> = Vec::with_capacity(text.len());
    let mut chars = text.chars().enumerate().peekable();
    while let Some((index, c)) = chars.next() {
        match c {
            '0' if matches!(chars.peek(), Some((_, 'x' | 'X'))) => {
                chars.next();
            }
            c if c.is_ascii_hexdigit() => digits.push(c as u8),
            c if is_hex_separator(c) => {}
            _ => {
                return Err(HexError::NonHex {
                    position: index + 1,
                })
            }
        }
    }
    if !digits.len().is_multiple_of(2) {
        return Err(HexError::OddLength {
            digits: digits.len(),
        });
    }
    Ok(digits
        .chunks(2)
        .map(|pair| {
            let hi = (pair[0] as char).to_digit(16).unwrap_or(0) as u8;
            let lo = (pair[1] as char).to_digit(16).unwrap_or(0) as u8;
            (hi << 4) | lo
        })
        .collect())
}

/// Whether [`decode_hex`] skips `c` between digits.
pub(super) fn is_hex_separator(c: char) -> bool {
    c.is_whitespace() || matches!(c, ',' | ':' | '-' | '_' | '{' | '}' | ';' | '"' | '\'')
}

/// Lowercase hex of `bytes`, no separators.
pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `token` is exactly `bytes` bytes of contiguous hex (a `0x`
/// prefix allowed).
pub(super) fn is_hex_token(token: &str, bytes: usize) -> bool {
    let t = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
        .unwrap_or(token);
    t.len() == bytes * 2 && t.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Interprets an input file as a key value.
///
/// Prefers decoded hex when its length is supported, then raw bytes when
/// their length is supported. If neither length is supported, returns the
/// decoded bytes when available, or the original bytes.
pub(super) fn value_bytes(bytes: &[u8]) -> Vec<u8> {
    let key_sized = |len: usize| matches!(len, 0x10 | 0x20 | 0x40);
    let decoded = std::str::from_utf8(bytes)
        .ok()
        .filter(|t| t.bytes().any(|b| b.is_ascii_hexdigit()))
        .and_then(|t| decode_hex(t).ok());
    match decoded {
        Some(d) if key_sized(d.len()) => d,
        _ if key_sized(bytes.len()) => bytes.to_vec(),
        Some(d) => d,
        None => bytes.to_vec(),
    }
}
