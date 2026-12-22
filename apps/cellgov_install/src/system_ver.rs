//! Orders PS3 system software versions and maps `PS3_SYSTEM_VER` to store keys.

/// A Sony system-software version, ordered numerically.
///
/// The fraction has four digits after right padding. For example,
/// `4.93` equals `04.9300` and sorts below `04.9312`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SystemVersion {
    major: u32,
    minor: u32,
}

impl SystemVersion {
    /// Parses a `u32` major followed by a dot and one to four ASCII fraction digits.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let (major, minor) = value.split_once('.')?;
        if minor.is_empty() || minor.len() > 4 || !minor.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut padded = minor.to_string();
        while padded.len() < 4 {
            padded.push('0');
        }
        Some(Self {
            major: major.parse().ok()?,
            minor: padded.parse().ok()?,
        })
    }

    /// Formats the unpadded major and the first two fraction digits as a store key.
    #[must_use]
    pub fn store_key(self) -> String {
        format!("{}.{:02}", self.major, self.minor / 100)
    }
}

/// Why a `PS3_SYSTEM_VER` value names no firmware version key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("PS3_SYSTEM_VER {value:?} is not of the form MM.mmmm (two digits, a dot, four digits)")]
pub struct SystemVerError {
    /// The value as the table spelled it.
    pub value: String,
}

/// The store's firmware version key for a `PS3_SYSTEM_VER` value.
///
/// The result is spelled the way the firmware's own `version.txt`
/// spells it: `01.5000` becomes `1.50`.
///
/// # Errors
///
/// [`SystemVerError`] unless `value` is two ASCII digits, a dot, and
/// four ASCII digits.
pub fn firmware_version_key(value: &str) -> Result<String, SystemVerError> {
    let refuse = || SystemVerError {
        value: value.to_string(),
    };
    let (major, minor) = value.split_once('.').ok_or_else(refuse)?;
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(major, 2) || !digits(minor, 4) {
        return Err(refuse());
    }
    SystemVersion::parse(value)
        .map(SystemVersion::store_key)
        .ok_or_else(refuse)
}

#[cfg(test)]
#[path = "tests/system_ver_tests.rs"]
mod tests;
