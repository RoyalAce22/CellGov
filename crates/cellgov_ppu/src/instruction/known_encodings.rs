//! The documented encodings that the decoder has no arm for.
//!
//! The decoder reads these sorted tables, so that its
//! [`crate::instruction::PpuDecodeError`] tells a documented but
//! unimplemented word from an undocumented one.
//! [`OPCODE_GAPS`] keys on `(primary, xo)`. [`MFSPR_GAPS`],
//! [`MFTB_GAPS`] and [`MTSPR_GAPS`] key on the SPR / TBR number after
//! the half-swap.

/// A documented encoding the decoder cannot yet turn into a
/// [`crate::instruction::PpuInstruction`] variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpcodeGap {
    /// Primary opcode (top 6 bits of the encoding).
    pub primary: u8,
    /// Extended opcode value, held in 16 bits. The form sets its width,
    /// for example 10 bits for an X-form and 9 bits for an XO-form.
    pub xo: u16,
    /// The mnemonic that the specification gives this encoding.
    pub mnemonic: &'static str,
}

/// A documented SPR / TBR selector that the `mfspr`, `mftb` or `mtspr`
/// arm does not route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SprGap {
    /// 10-bit SPR / TBR number after the XFX half-swap.
    pub spr: u16,
    /// The mnemonic of the read or write.
    pub mnemonic: &'static str,
}

/// Sort key for [`OPCODE_GAPS`]: `(primary, xo)` lexicographic.
const fn opcode_key(primary: u8, xo: u16) -> u32 {
    ((primary as u32) << 16) | (xo as u32)
}

/// The [`OPCODE_GAPS`] row of a `(primary, xo)`, or `None` when the
/// table does not list it.
///
/// O(log N) binary search with no allocation.
pub fn opcode_gap(primary: u8, xo: u16) -> Option<OpcodeGap> {
    let k = opcode_key(primary, xo);
    OPCODE_GAPS
        .binary_search_by_key(&k, |row| opcode_key(row.primary, row.xo))
        .ok()
        .map(|i| OPCODE_GAPS[i])
}

/// The XFX instruction that [`spr_gap`] looks up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SprDirection {
    /// `mfspr` at primary 31 / XO 339 (read SPR -> RT).
    MfSpr,
    /// `mftb`  at primary 31 / XO 371 (read TBR -> RT).
    MfTb,
    /// `mtspr` at primary 31 / XO 467 (write SPR <- RS).
    MtSpr,
}

impl SprDirection {
    /// The opcode name that the error display uses.
    pub fn op_mnemonic(self) -> &'static str {
        match self {
            Self::MfSpr => "mfspr",
            Self::MfTb => "mftb",
            Self::MtSpr => "mtspr",
        }
    }
}

/// The gap row of `spr` in the table of `direction`, or `None` when
/// the table does not list it.
pub fn spr_gap(direction: SprDirection, spr: u16) -> Option<SprGap> {
    let table: &[SprGap] = match direction {
        SprDirection::MfSpr => MFSPR_GAPS,
        SprDirection::MfTb => MFTB_GAPS,
        SprDirection::MtSpr => MTSPR_GAPS,
    };
    table
        .binary_search_by_key(&spr, |row| row.spr)
        .ok()
        .map(|i| table[i])
}

/// The documented `(primary, xo)` encodings that the decoder has no
/// arm for.
///
/// Sorted by `(primary, xo)` for the binary search of [`opcode_gap`].
pub const OPCODE_GAPS: &[OpcodeGap] = &[];

// The SPR / TBR operand gaps: one table for each XFX direction.

/// The user SPRs whose `mfspr` read CellGov does not implement. A
/// privileged or reserved SPR has no row, because it decodes to the
/// instruction that the PPE refuses.
///
/// Sorted by `spr` for the binary search of [`spr_gap`].
pub const MFSPR_GAPS: &[SprGap] = &[];

/// The TBRs whose `mftb` read CellGov does not implement. The two
/// defined TBRs, 268 (TB) and 269 (TBU), are implemented.
pub const MFTB_GAPS: &[SprGap] = &[];

/// The user SPRs whose `mtspr` write CellGov does not implement.
///
/// Sorted by `spr` for the binary search of [`spr_gap`].
pub const MTSPR_GAPS: &[SprGap] = &[];

#[cfg(test)]
#[path = "tests/known_encodings_tests.rs"]
mod tests;
