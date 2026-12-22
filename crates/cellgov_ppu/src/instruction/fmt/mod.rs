//! Assembly-text rendering for [`PpuInstruction`].
//!
//! [`AsmText`] renders an instruction that is already decoded. It reads
//! no raw word and holds no opcode table. A branch target renders as an
//! absolute address, so the adapter carries the instruction's own `addr`.
//!
//! Output is ASCII-only and allocation-free in the steady state. No
//! `match` over [`PpuInstruction`] has a `_` arm, so a new variant needs
//! its own rendering.
//!
//! The `simplify` table of extended mnemonics is consulted before the
//! canonical rendering. Each rewrite has an exact structural gate.
//!
//! [PPC-Book1 p:154 s:B.2.4] at-bit prediction suffixes; assemblers
//! default the at bits to 0b00, and this renderer drops them.
//!
//! [`PpuInstruction`]: super::PpuInstruction

mod mnemonic;
mod render;
mod simplify;
mod text;

pub use text::AsmText;

#[cfg(test)]
#[path = "tests/fmt_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/fmt_guard_tests.rs"]
mod guard_tests;
