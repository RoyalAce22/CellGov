//! Guest memory model: committed [`GuestMemory`] and pending [`StagingMemory`].
//!
//! Shared writes enter through [`StagedWrite`] batches; no direct
//! `write_u32(addr, value)` API is exposed. Region metadata (page-size class,
//! access mode) lives on [`Region`]. [`GuestMemory`] keeps its regions
//! sorted by address. The caller chooses the addresses: a title boot
//! uses LV2 virtual addresses and a kernel boot uses real addresses.

#![cfg_attr(test, allow(clippy::unwrap_used))]
#![cfg_attr(
    not(test),
    forbid(
        clippy::disallowed_methods,
        clippy::disallowed_macros,
        clippy::print_stdout,
        clippy::print_stderr,
        clippy::dbg_macro
    )
)]

pub mod addr;
pub mod be;
pub mod guest;
pub mod hash;
pub mod lanes;
pub mod range;
pub mod scheme;
pub mod staging;

pub use addr::GuestAddr;
pub use guest::{
    BatchDryRun, DmaView, DmaWindow, DmaWindowChange, FaultContext, FetchCode, FetchRefusal,
    GuestMemory, Line, MemError, OwnedBytes, PageSize, ProvisionalRead, Region, RegionAccess,
    RegionView, RegisterChange, RegisterExpiry, RegisterLine, RegisterOwned, RegisterPassBack,
    RegisterRule, RegisterStore, RegisterWord, READ_ONLY,
};
pub use hash::{
    fnv1a, indexed_key, multilinear_accumulate, multilinear_finish, multilinear_hash,
    multilinear_lane_delta, Fnv1aHasher,
};
pub use range::ByteRange;
pub use staging::{StagedWrite, StagingMemory};
