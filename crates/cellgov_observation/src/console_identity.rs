//! Operator-supplied console identity.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Replaces the synthetic identity for byte parity with the operator's console.
///
/// An override disables the anchor check because it changes the instruction stream.
/// The text form is `<product code>,<product sub code>,<MAC address>`, for example
/// `0x84,0x8,02:00:00:00:00:01`. The identifier scan recognizes the MAC address.
///
/// The override takes no device ID, because the run identity prints the
/// override and a real device ID must stay secret. The served device ID
/// takes the two codes from the override. Its last 8 bytes stay synthetic,
/// so the ID does not match the operator's console.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ConsoleIdentityOverride {
    /// The product code.
    pub product_code: u16,
    /// The product sub code.
    pub product_sub_code: u16,
    /// The network device's MAC address, in the low 48 bits.
    pub mac_address: u64,
}

/// Why a text is not a [`ConsoleIdentityOverride`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConsoleIdentityParseError {
    /// The text does not hold exactly three comma-separated fields.
    #[error(
        "{text:?} is not <product code>,<product sub code>,<MAC address>, such as \
         0x84,0x8,02:00:00:00:00:01"
    )]
    Fields {
        /// The text as given.
        text: String,
    },
    /// A code is not a 16-bit number, in decimal or with a `0x` prefix.
    #[error("{field} {value:?} is not a 16-bit number, in decimal or with a 0x prefix")]
    Code {
        /// The name of the field.
        field: &'static str,
        /// The field as given.
        value: String,
    },
    /// The MAC address is not six two-digit hexadecimal parts that `:`
    /// joins.
    #[error("MAC address {value:?} is not six two-digit hexadecimal parts that ':' joins")]
    MacAddress {
        /// The field as given.
        value: String,
    },
}

impl FromStr for ConsoleIdentityOverride {
    type Err = ConsoleIdentityParseError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let fields: Vec<&str> = text.split(',').collect();
        let [code, sub_code, mac] = fields[..] else {
            return Err(ConsoleIdentityParseError::Fields {
                text: text.to_string(),
            });
        };
        Ok(Self {
            product_code: parse_code("product code", code)?,
            product_sub_code: parse_code("product sub code", sub_code)?,
            mac_address: parse_mac(mac)?,
        })
    }
}

fn parse_code(field: &'static str, value: &str) -> Result<u16, ConsoleIdentityParseError> {
    let (digits, radix) = match value.strip_prefix("0x") {
        Some(hex) => (hex, 16),
        None => (value, 10),
    };
    // `from_str_radix` also takes a leading `+`, which the text form does
    // not hold.
    let parsed = digits
        .chars()
        .all(|c| c.is_digit(radix))
        .then(|| u16::from_str_radix(digits, radix).ok())
        .flatten();
    parsed.ok_or_else(|| ConsoleIdentityParseError::Code {
        field,
        value: value.to_string(),
    })
}

fn parse_mac(value: &str) -> Result<u64, ConsoleIdentityParseError> {
    let refused = || ConsoleIdentityParseError::MacAddress {
        value: value.to_string(),
    };
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != 6 {
        return Err(refused());
    }
    let mut mac = 0u64;
    for part in parts {
        if part.len() != 2 || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(refused());
        }
        let byte = u8::from_str_radix(part, 16).map_err(|_| refused())?;
        mac = (mac << 8) | u64::from(byte);
    }
    Ok(mac)
}

impl fmt::Display for ConsoleIdentityOverride {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "0x{:x},0x{:x},",
            self.product_code, self.product_sub_code
        )?;
        let bytes = self.mac_address.to_be_bytes();
        for (i, byte) in bytes[2..].iter().enumerate() {
            if i > 0 {
                f.write_str(":")?;
            }
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl TryFrom<String> for ConsoleIdentityOverride {
    type Error = ConsoleIdentityParseError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<ConsoleIdentityOverride> for String {
    fn from(identity: ConsoleIdentityOverride) -> Self {
        identity.to_string()
    }
}

#[cfg(test)]
#[path = "tests/console_identity_tests.rs"]
mod tests;
