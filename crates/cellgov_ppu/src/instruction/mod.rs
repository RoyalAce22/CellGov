//! Typed PPU instruction forms.
//!
//! Decode produces these forms and execute consumes them. A word that
//! the decoder refuses resolves through [`known_encodings`] to
//! [`PpuDecodeError::DecoderArmUnimplemented`] or to
//! [`PpuDecodeError::EncodingNotRecognized`].

mod branch;
mod classes;
mod decode_error;
pub mod encode;
pub mod fmt;
mod fused_pair;
pub mod fuzz;
mod insn;
pub mod known_encodings;
pub mod ops;
mod refused_words;

pub use branch::{branch_target, BranchOffset};
pub(crate) use classes::Facility;
pub use decode_error::{Locator, PpuDecodeError};
pub use fmt::AsmText;
pub use fused_pair::{FusedPair, FusedPairKind};
pub use insn::{PpuInstruction, PpuInstructionKind};
pub use known_encodings::{OpcodeGap, SprDirection, SprGap};
pub use ops::{Fp59Op, Fp63Op, VaOp, VxOp};
pub use refused_words::{ppe_illegal_mnemonic, ppe_privileged_mnemonic, spr_number};
