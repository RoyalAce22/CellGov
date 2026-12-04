//! The r3 values that lv1 checks build: a mark over the zero-extended
//! status. Two encodings exist, so each has its own helper.

use crate::lv1::status::zero_extended;

/// The r3 of a check whose high word holds `mark`.
pub(crate) fn high_word_marked(mark: u64, status: i64) -> u64 {
    (mark << 32) | zero_extended(status)
}

/// The r3 of a check that stores `mark` (1 or more) as one bit: bit
/// (mark + 31) over the zero-extended status.
pub(crate) fn bit_marked(mark: u32, status: i64) -> u64 {
    (1u64 << (mark + 31)) | zero_extended(status)
}
