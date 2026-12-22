//! PlayStation Update Package (PUP) container constants.
//!
//! Locate a payload by entry id. Entries do not have fixed positions.
//!
//! Facts: `topic:pup_payload_layout`.

/// Bytes of the fixed header at file offset 0, and the offset of the entry table.
pub const PUP_HEADER_SIZE: usize = 0x30;

/// Bytes of one entry-table record, and of one hash-table record.
pub const PUP_RECORD_SIZE: usize = 0x20;

/// `update_files.tar`, which holds the firmware packages.
pub const ENTRY_ID_UPDATE_FILES: u64 = 0x300;

/// `version.txt`, whose first line holds the firmware version displayed to the user.
pub const ENTRY_ID_VERSION_TXT: u64 = 0x100;

/// The firmware version key a PUP's `version.txt` payload names.
///
/// The payload's first line is `<major>.<minor>` with a two-digit
/// minor. The key drops a leading zero on the major, so it spells the
/// version the way [`crate::format::dev_flash::parse_version_txt`] reads it out
/// of the installed tree. `None` unless the first line has that shape.
pub fn parse_pup_version_txt(text: &str) -> Option<String> {
    let line = text.lines().next()?.trim();
    let (major, minor) = line.split_once('.')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(major) || minor.len() != 2 || !digits(minor) {
        return None;
    }
    let major = major.trim_start_matches('0');
    Some(format!(
        "{}.{minor}",
        if major.is_empty() { "0" } else { major }
    ))
}

#[cfg(test)]
#[path = "tests/pup_tests.rs"]
mod tests;
