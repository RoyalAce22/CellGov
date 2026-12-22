//! Decodes PPU `sc` register state into typed LV2 requests.
//! [`classify()`] returns an [`Lv2Request`] for every input.
//! Pointer fields hold 32-bit guest effective addresses.
//! A checked unsigned 32-bit argument requires a zero high word. Some slots,
//! such as SPU local-store addresses, take the low word directly.
//! [`Lv2Request::Unsupported`] retains raw registers so its handlers can apply
//! their own checks. For an ID out-pointer, the runtime must make the
//! guest-memory write visible before the caller resumes with `CELL_OK`.

mod classify;
pub mod fidelity;
mod types;

pub use classify::{classify, classify_with_lev, RUNTIME_FAST_PATH};
pub use types::{Lv2Request, Lv2RequestKind};
