//! Decodes PPU `sc` registers into typed LV2 requests.
//! [`classify()`] returns an [`Lv2Request`] for every input.
//! Pointer fields hold 32-bit guest effective addresses.
//! Checked unsigned 32-bit arguments require a zero high word.
//! SPU local-store addresses and the event flag id of a wait or trywait take the low word directly.
//! Handlers check the raw registers in [`Lv2Request::Unsupported`].
//! For an ID out-pointer, the runtime publishes the write before the caller resumes with `CELL_OK`.

mod classify;
pub mod fidelity;
mod types;

pub use classify::{classify, classify_with_lev, RUNTIME_FAST_PATH};
pub use types::{Lv2Request, Lv2RequestKind};
