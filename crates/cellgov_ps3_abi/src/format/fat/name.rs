//! The conversion of a file name to a short name of 8 and 3 characters.
//!
//! Facts: `topic:lv2.fat.entry_write`.

/// The largest number of characters of a long name.
///
/// The kernel's path lookup accepts long name entries with the numbers 1 to
/// 20. The limit is below their 260 characters.
///
/// Facts: `lv2.fat.directory.sequence_number`.
pub const LONG_NAME_LIMIT: usize = 255;

/// The first number that has too many digits for the numeric tail of a
/// short name. With 6 digits, 1 character of the base is left.
///
/// The kernel's conversion takes each number below the limit. Its directory
/// writer counts in 16 bits, and makes no tail above 32,767.
///
/// Facts: `lv2.fat.entry_write.tail_width`.
pub const NUMERIC_TAIL_LIMIT: u32 = 1_000_000;

const BASE_BYTES: usize = 8;
const EXTENSION_BYTES: usize = 3;

/// How a short name differs from the name that it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NameChange {
    /// The two names are the same.
    None,
    /// Only the case of letters differs.
    Case,
    /// The conversion lost a character. The short name needs a numeric
    /// tail.
    Lossy,
}

/// The short name of a file name, before a numeric tail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortName {
    base: Vec<u8>,
    extension: Vec<u8>,
    change: NameChange,
}

impl ShortName {
    /// The short name of `name`, or `None` for one of these names:
    /// - an empty name;
    /// - a name that starts or ends with a full stop or a space;
    /// - a name with a character that is not printable ASCII, or is one of
    ///   `" * / : < > ? \ |`.
    ///
    /// The limits on the first and the last character, and the refusal of a
    /// character that is not ASCII, are CellGov's own.
    pub fn of(name: &str) -> Option<Self> {
        let at_edge = |c: char| matches!(c, '.' | ' ');
        if name.is_empty() || name.starts_with(at_edge) || name.ends_with(at_edge) {
            return None;
        }
        let (base, extension) = name.rsplit_once('.').unwrap_or((name, ""));
        let mut change = NameChange::None;
        let base = convert(base, BASE_BYTES, &mut change)?;
        let extension = convert(extension, EXTENSION_BYTES, &mut change)?;
        Some(Self {
            base,
            extension,
            change,
        })
    }

    /// How the short name differs from the name.
    pub const fn change(&self) -> NameChange {
        self.change
    }

    /// The 11 bytes of the name, with no numeric tail.
    pub fn to_bytes(&self) -> [u8; 11] {
        padded(&self.base, &self.extension)
    }

    /// The 11 bytes of the name with the numeric tail `number`, or `None`
    /// when `number` is [`NUMERIC_TAIL_LIMIT`] or more.
    pub fn with_tail(&self, number: u32) -> Option<[u8; 11]> {
        if number >= NUMERIC_TAIL_LIMIT {
            return None;
        }
        let tail = format!("~{number}");
        let kept = self.base.len().min(BASE_BYTES - tail.len());
        let mut base = self.base[..kept].to_vec();
        base.extend_from_slice(tail.as_bytes());
        Some(padded(&base, &self.extension))
    }
}

/// `base` and `extension` in their fields of 8 and 3 bytes, filled with
/// spaces.
fn padded(base: &[u8], extension: &[u8]) -> [u8; 11] {
    let mut name = [b' '; BASE_BYTES + EXTENSION_BYTES];
    name[..base.len()].copy_from_slice(base);
    name[BASE_BYTES..BASE_BYTES + extension.len()].copy_from_slice(extension);
    name
}

/// The converted characters of `part`, at most `limit` of them. Raises
/// `change` to what the conversion lost. The answer is `None` when the
/// kernel's table refuses a character, or when a character is not ASCII.
fn convert(part: &str, limit: usize, change: &mut NameChange) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(limit);
    for c in part.bytes() {
        let (kept, effect) = match c {
            0x00..=0x1F | 0x7F..=0xFF => return None,
            b'"' | b'*' | b'/' | b':' | b'<' | b'>' | b'?' | b'\\' | b'|' => return None,
            b'+' | b',' | b';' | b'=' | b'[' | b']' => (Some(b'_'), NameChange::Lossy),
            b' ' | b'.' => (None, NameChange::Lossy),
            b'a'..=b'z' => (Some(c.to_ascii_uppercase()), NameChange::Case),
            _ => (Some(c), NameChange::None),
        };
        *change = (*change).max(effect);
        match kept {
            Some(_) if out.len() == limit => *change = NameChange::Lossy,
            Some(kept) => out.push(kept),
            None => {}
        }
    }
    Some(out)
}

#[cfg(test)]
#[path = "tests/name_tests.rs"]
mod tests;
