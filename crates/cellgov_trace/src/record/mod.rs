//! The binary trace record format uses a one-byte tag followed by a fixed-length payload.
//! All multi-byte integers use little-endian order. The format fixes existing tags,
//! field layouts, and enum discriminants. Append new variants with greater tags.

mod codec;
mod error;
mod hypercall_codec;
mod reasons;
mod trace_record;

pub use error::DecodeError;
pub use reasons::{
    HashCheckpointKind, HostWriter, TracedBarrierKind, TracedBlockReason, TracedEffectKind,
    TracedHypercallDisposition, TracedInvariantBreakReason, TracedSyscallDisposition,
    TracedWakeReason, TracedYieldReason,
};
pub use trace_record::{
    TraceRecord, CONSOLE_RECORD_BYTES, SEQUENCE_DCBST, SEQUENCE_ICBI, SEQUENCE_SYNC,
    TRACE_FORMAT_VERSION,
};

#[cfg(test)]
#[path = "tests/record_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/record_len_tests.rs"]
mod len_tests;

#[cfg(test)]
#[path = "tests/record_identity_tests.rs"]
mod identity_tests;

#[cfg(test)]
#[path = "tests/record_host_write_tests.rs"]
mod host_write_tests;

#[cfg(test)]
#[path = "tests/record_format_version_tests.rs"]
mod format_version_tests;

#[cfg(test)]
#[path = "tests/record_scheme_tests.rs"]
mod scheme_tests;

#[cfg(test)]
#[path = "tests/record_code_fetch_tests.rs"]
mod code_fetch_tests;

#[cfg(test)]
#[path = "tests/record_interrupt_delivered_tests.rs"]
mod interrupt_delivered_tests;

#[cfg(test)]
#[path = "tests/record_hypercall_tests.rs"]
mod hypercall_tests;

#[cfg(test)]
#[path = "tests/record_ppu_state_flag_tests.rs"]
mod ppu_state_flag_tests;
