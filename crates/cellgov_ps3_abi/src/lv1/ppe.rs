//! The logical PPE of a partition:
//! - the handler of `get_logical_ppe_id` (hypercall 69) and the
//!   registers it returns;
//! - where lv1 keeps the id;
//! - the logical PPE id of the GameOS partition.
//!
//! The handler facts come from the 4.93 `lv1.self`, decrypted offline
//! and read with `cellgov dev disasm`. The repository holds no byte of
//! lv1, only these facts.
//!
//! The handler returns 0, `LV1_SUCCESS`, in r3, the logical PPE id in r4,
//! and 0 in r5 to r10.
//!
//! The logical PPE id is the id of the logical PPE object in its
//! partition's object table. The table's allocator takes the first free
//! id of the table. The partition's other objects decide the id, and no
//! image read gives it. The repository gives it; see
//! [`game_os_logical_ppe_id`].
//!
//! Facts: `docs/reference/facts/lv1/partition.md`, sections
//! `get_logical_ppe_id` and `The logical PPE id`. The allocator's choice
//! of the first free id is in `docs/reference/facts/lv1/interrupt.md`,
//! section `The port id`.

use super::partition::LPAR_ID_GAME_OS;
use super::repository::{field, first_field, lookup, RepositoryKey};

/// The handler of hypercall 69 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogicalPpeIdHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `get_logical_ppe_id` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 69 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const LOGICAL_PPE_ID_HANDLERS: &[LogicalPpeIdHandler] = &[LogicalPpeIdHandler {
    firmware: "4.93",
    handler: 0x2E8F38,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn logical_ppe_id_handler(firmware: &str) -> Option<&'static LogicalPpeIdHandler> {
    LOGICAL_PPE_ID_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The repository node that holds the id of the GameOS partition's first
/// logical PU: `bi.pu` at PU index 0.
///
/// Linux `arch/powerpc/platforms/ps3/repository.c`,
/// `ps3_repository_read_pu_id`, reads this node. Its first value is the
/// PU id.
pub const GAME_OS_PU_ID_NODE: RepositoryKey = RepositoryKey {
    lpar: LPAR_ID_GAME_OS,
    n1: first_field(b"bi", 0),
    n2: field(b"pu", 0),
    n3: 0,
    n4: 0,
};

/// The console capture of the 4.93 kernel's two per-thread records.
///
/// The value is the capture's ID in the microtest suite. The capture is
/// of the reference console. Each record holds the r4 of the kernel's boot
/// `get_logical_ppe_id` call at +0x08. Its README gives the method and
/// the analysis.
pub const LOGICAL_PPE_RECORD_CAPTURE: &str = "lv2_logical_ppe_record";

/// The logical PPE id that lv1 gives the GameOS partition at the
/// firmware version `firmware`, or `None` when no source gives it.
///
/// The id is the first value of [`GAME_OS_PU_ID_NODE`]. The PU id and the
/// logical PPE id are one id.
///
/// Facts: `docs/reference/facts/lv1/partition.md`, section
/// `The logical PPE id of the GameOS partition`.
pub fn game_os_logical_ppe_id(firmware: &str) -> Option<u64> {
    lookup(&GAME_OS_PU_ID_NODE, firmware).map(|node| node.v1)
}

#[cfg(test)]
#[path = "tests/ppe_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/ppe_console_tests.rs"]
mod console_tests;
