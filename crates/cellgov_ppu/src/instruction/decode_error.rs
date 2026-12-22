//! [`PpuDecodeError`]: the decoder's error for a 32-bit word that has
//! no decoder arm or matches no documented Cell BE PPU encoding.
//!
//! A word that [`super::known_encodings`] lists gives
//! [`PpuDecodeError::DecoderArmUnimplemented`] with its mnemonic. Any
//! other word gives [`PpuDecodeError::EncodingNotRecognized`] with the
//! raw word only.

/// The table row behind a [`PpuDecodeError::DecoderArmUnimplemented`]:
/// an opcode gap or an SPR / TBR operand gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locator {
    /// The encoding's `(primary, xo)` pair has no decoder arm.
    Opcode {
        /// Primary opcode (top 6 bits).
        primary: u8,
        /// Extended opcode, of a width that the form sets, held in 16 bits.
        xo: u16,
    },
    /// The SPR or TBR number of an `mfspr`, `mftb` or `mtspr` has no
    /// decoder handling.
    Spr {
        /// The opcode name: `"mfspr"`, `"mftb"`, or `"mtspr"`.
        op_mnemonic: &'static str,
        /// 10-bit SPR / TBR number after the half-swap is undone.
        spr: u16,
    },
}

/// Why decoding failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PpuDecodeError {
    /// The `known_encodings` tables list the encoding or SPR / TBR
    /// selector, but the decoder has no arm for it.
    #[error("{}", display_arm_unimplemented(*locator, mnemonic))]
    DecoderArmUnimplemented {
        /// What the lookup returned.
        locator: Locator,
        /// The mnemonic that the specification gives the looked-up key.
        mnemonic: &'static str,
        /// The raw 32-bit word.
        raw: u32,
    },
    /// No `known_encodings` table lists the word. The word may be data,
    /// a misaligned execution point, or a Cell encoding that the tables
    /// omit.
    #[error("no documented encoding for raw 0x{raw:08x}")]
    EncodingNotRecognized {
        /// The raw 32-bit word.
        raw: u32,
    },
}

impl PpuDecodeError {
    /// The raw 32-bit word that triggered the rejection.
    pub fn raw(&self) -> u32 {
        match self {
            Self::DecoderArmUnimplemented { raw, .. } | Self::EncodingNotRecognized { raw, .. } => {
                *raw
            }
        }
    }
}

/// The Display text of [`PpuDecodeError::DecoderArmUnimplemented`].
fn display_arm_unimplemented(locator: Locator, mnemonic: &str) -> String {
    match locator {
        Locator::Opcode { primary, xo } => {
            format!("missing {mnemonic} (primary {primary}, xo {xo})")
        }
        Locator::Spr { op_mnemonic, spr } => {
            format!("missing {mnemonic} ({op_mnemonic}, SPR {spr})")
        }
    }
}

#[cfg(test)]
#[path = "tests/decode_error_tests.rs"]
mod tests;
