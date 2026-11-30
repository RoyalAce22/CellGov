//! The logical SPE of a partition: the hypercalls that construct a
//! logical SPE, get its irq outlets, and set its transition notifier,
//! its run timeout and its interrupt masks.
//!
//! A type 1 logical SPE is an object in the partition's object table.
//! lv1 gives it two regions:
//! - an area of [`LOGICAL_SPE_AREA_SIZE`] bytes, which holds the local
//!   store at offset 0, the problem state area at
//!   [`LOGICAL_SPE_PROBLEM_OFFSET`] and the priv2 area at
//!   [`LOGICAL_SPE_PRIV2_OFFSET`];
//! - a shadow page, whose bytes are 0 after the call, and which the
//!   partition can map only with a read only entry.
//!
//! The SPE has one irq outlet for each of its [`SPE_IRQ_CLASSES`]
//! interrupt classes. Each outlet is also an object in the partition's
//! object table.
//!
//! The items, by group:
//! - `construct_logical_spe` (57): [`CONSTRUCT_LOGICAL_SPE_HANDLERS`],
//!   [`CONSTRUCT_LOGICAL_SPE_WORKERS`], [`LOGICAL_SPE_TYPE_0`],
//!   [`LOGICAL_SPE_TYPE_1`], [`LOGICAL_SPE_TYPE_2`],
//!   [`LOGICAL_SPE_TYPE_0_STATE`], and the area from
//!   [`LOGICAL_SPE_AREA_SIZE`].
//! - The shadow page in `write_htab_entry` (1):
//!   [`WRITE_HTAB_SHADOW_PAGE_SIZE_R3`],
//!   [`WRITE_HTAB_SHADOW_WRITABLE_R3`] and
//!   [`WRITE_HTAB_DEAD_SPE_REGION_R3`].
//! - `get_spe_irq_outlet` (78): [`SPE_IRQ_OUTLET_HANDLERS`] and
//!   [`SPE_IRQ_CLASSES`].
//! - `set_spe_transition_notifier` (64):
//!   [`SPE_TRANSITION_NOTIFIER_HANDLERS`],
//!   [`LOGICAL_SPE_TYPE_1_TRANSITION_MASK`],
//!   [`SET_SPE_TRANSITION_NOTIFIER_MASK_R3`],
//!   [`SET_SPE_TRANSITION_NOTIFIER_SPE_NO_ENTRY_R3`] and
//!   [`SET_SPE_TRANSITION_NOTIFIER_PORT_NO_ENTRY_R3`].
//! - `logical_spu_set_run_timeout` (138): [`SPE_RUN_TIMEOUT_HANDLERS`] and
//!   [`SPE_RUN_TIMEOUT_NO_ENTRY_R3`].
//! - `enable_logical_spe` (207): [`ENABLE_LOGICAL_SPE_HANDLERS`],
//!   [`LOGICAL_SPE_TYPE_1_STATE`], [`ENABLE_LOGICAL_SPE_STATE`] and
//!   [`ENABLE_LOGICAL_SPE_NO_ENTRY_R3`].
//! - `destruct_logical_spe` (54): [`DESTRUCT_LOGICAL_SPE_HANDLERS`],
//!   [`DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3`] and
//!   [`DESTRUCT_LOGICAL_SPE_BUSY_BIT`].
//! - `set_spe_interrupt_mask` (61): [`SPE_INTERRUPT_MASK_HANDLERS`],
//!   [`SPE_INTERRUPT_CLASS_MASKS`], [`SET_SPE_INTERRUPT_MASK_CLASS_R3`]
//!   and [`SET_SPE_INTERRUPT_MASK_NO_ENTRY_R3`].
//! - `clear_spe_interrupt_status` (66):
//!   [`CLEAR_SPE_INTERRUPT_STATUS_HANDLERS`],
//!   [`CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3`],
//!   [`CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3`],
//!   [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`],
//!   [`LOGICAL_SPE_TYPE_1_FLAGS`], [`LOGICAL_SPE_TYPE_1_STARTED_FLAGS`]
//!   and [`LOGICAL_SPE_TYPE_1_RUNNING_FLAGS`].
//! - The GameOS kernel's boot: the spe id and the outlet ids in
//!   [`GAME_OS_SPE_CALLS`].
//!
//! The facts come from the 4.93 `lv1.self` and `lv2_kernel.self`, read
//! with `cellgov dev disasm`, and from console captures. The firmware
//! readings behind them are in `docs/architecture/hypervisor.md`.

use crate::lv1::status::{zero_extended, LV1_ACCESS_VIOLATION};

/// The handler of hypercall 57 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstructLogicalSpeHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `construct_logical_spe` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 57 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const CONSTRUCT_LOGICAL_SPE_HANDLERS: &[ConstructLogicalSpeHandler] =
    &[ConstructLogicalSpeHandler {
        firmware: "4.93",
        handler: 0x31AB6C,
    }];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn construct_logical_spe_handler(
    firmware: &str,
) -> Option<&'static ConstructLogicalSpeHandler> {
    CONSTRUCT_LOGICAL_SPE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The SPE type whose worker CellGov read: the type 1 worker
/// [OFW-4.93 lv1 a:0x31588C].
pub const LOGICAL_SPE_TYPE_1: u64 = 1;

/// The SPE type that the 4.93 kernel passes in r9 of its construct before
/// its `enable_logical_spe` call
/// [OFW-4.93 lv2_kernel a:0x80000000000356A8-0x80000000000356DC]
/// [OFW-4.93 lv2_kernel a:0x8000000000035704-0x8000000000035710].
pub const LOGICAL_SPE_TYPE_0: u64 = 0;

/// The SPE type that the 4.93 kernel passes in r9 of its construct after a
/// `destruct_logical_spe` call
/// [OFW-4.93 lv2_kernel a:0x8000000000036320-0x8000000000036358].
pub const LOGICAL_SPE_TYPE_2: u64 = 2;

/// The worker of one SPE type in one firmware's handler of hypercall 57.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstructLogicalSpeWorker {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The SPE type in r9 of the call.
    pub spe_type: u64,
    /// The address of the worker.
    pub worker: u32,
}

/// Each worker of the handler, by firmware and SPE type.
///
/// The 4.93 handler keeps r9 in r28 [OFW-4.93 lv1 a:0x31ABA0]
/// [OFW-4.93 lv1 a:0x31AC30] [OFW-4.93 lv1 a:0x31A3A4], tests the type in
/// r28 [OFW-4.93 lv1 a:0x31A684-0x31A6A0], and branches to these workers:
/// - type 0: 0x2FB734 [OFW-4.93 lv1 a:0x31A7EC];
/// - type 1: 0x31588C [OFW-4.93 lv1 a:0x31A72C];
/// - type 2: 0x3186CC [OFW-4.93 lv1 a:0x31A790].
///
/// For another type, the handler returns `LV1_ILLEGAL_PARAMETER_VALUE`
/// with r9 marked [OFW-4.93 lv1 a:0x31A6A4-0x31A6B4].
///
/// Each worker gives the new SPE the first free id of the partition's
/// object table, as lv1 gives a port its id (see [`super::event_port`]):
/// - The type 0 and type 2 workers call 0x2FB284
///   [OFW-4.93 lv1 a:0x2FB7D8] [OFW-4.93 lv1 a:0x318770], which calls the
///   SPE constructor 0x2FA614 with the SPE [OFW-4.93 lv1 a:0x2FB2A4]
///   [OFW-4.93 lv1 a:0x2FB2BC]. The type 1 worker calls 0x2FA614 itself
///   [OFW-4.93 lv1 a:0x315948].
/// - 0x2FA614 calls the object constructor
///   [OFW-4.93 lv1 a:0x2FA63C-0x2FA650], which sets +72 to 0
///   [OFW-4.93 lv1 a:0x2CC6D0] and gives the table's allocator the address
///   of +72 [OFW-4.93 lv1 a:0x2CC6DC-0x2CC6EC]. The allocator writes the
///   id there [OFW-4.93 lv1 a:0x2CA42C].
/// - The type 0 worker stores the id at +72 through the pointer in its r6
///   [OFW-4.93 lv1 a:0x2FB784] [OFW-4.93 lv1 a:0x2FBA28-0x2FBA2C], after it
///   tests that +168 is 0 [OFW-4.93 lv1 a:0x2FBA1C-0x2FBA24]. It sets +168
///   to 1 [OFW-4.93 lv1 a:0x2FB858-0x2FB860], and its loop over the three
///   120-byte objects sets +168 back to 0 only when it builds all three
///   [OFW-4.93 lv1 a:0x2FB934-0x2FB964].
///
/// The type 0 and type 2 workers build the SPE the same way:
/// - The type 0 object is 432 bytes [OFW-4.93 lv1 a:0x2FB758]
///   [OFW-4.93 lv1 a:0x2FB7A8] and the type 2 object is 488 bytes
///   [OFW-4.93 lv1 a:0x3186F0] [OFW-4.93 lv1 a:0x318740]. The type 2
///   worker takes its id from 0x2FB284 too [OFW-4.93 lv1 a:0x318770].
/// - Each worker builds two areas. 0x2FECDC makes a 184-byte object
///   [OFW-4.93 lv1 a:0x2FECF8] for a 512 KB area [OFW-4.93 lv1 a:0x2FED4C],
///   and the worker keeps it at +416 [OFW-4.93 lv1 a:0x2FB86C-0x2FB874]
///   [OFW-4.93 lv1 a:0x318804-0x31880C]. 0x2FF4EC makes a 192-byte object
///   [OFW-4.93 lv1 a:0x2FF50C] for an area of `1 << r5` bytes, where r5 is
///   the worker's r5 [OFW-4.93 lv1 a:0x2FB780] [OFW-4.93 lv1 a:0x2FB878]
///   [OFW-4.93 lv1 a:0x318718] [OFW-4.93 lv1 a:0x318810]
///   [OFW-4.93 lv1 a:0x2FF560]. The worker keeps it at +424
///   [OFW-4.93 lv1 a:0x2FB888] [OFW-4.93 lv1 a:0x318820]. Each area object
///   holds the value that 0x2CEC78 returns for the area at +80
///   [OFW-4.93 lv1 a:0x2FED58-0x2FED80] [OFW-4.93 lv1 a:0x2FF580-0x2FF5B0]
///   [OFW-4.93 lv1 a:0x2CF478] [OFW-4.93 lv1 a:0x2CF4C8]. This is the
///   "area address" below.
/// - A loop builds three 160-byte objects [OFW-4.93 lv1 a:0x2FB8E8]
///   [OFW-4.93 lv1 a:0x31888C] and stores them at +120, +128 and +136
///   [OFW-4.93 lv1 a:0x2FB94C-0x2FB968] [OFW-4.93 lv1 a:0x3188F0-0x31890C].
///   Each holds a child object of 120 bytes for type 0
///   [OFW-4.93 lv1 a:0x2FB8BC] or 152 bytes for type 2
///   [OFW-4.93 lv1 a:0x318854].
/// - On success, a worker writes five values through its pointer arguments
///   [OFW-4.93 lv1 a:0x2FBA28-0x2FBA2C] [OFW-4.93 lv1 a:0x2FBAB0-0x2FBADC]
///   [OFW-4.93 lv1 a:0x318A60-0x318A90]: r6 gets the id (+72), r7 gets the
///   512 KB area's address, r9 gets that address + 0x40000, r8 gets that
///   address + 0x60000, and r10 gets the second area's address. The
///   failure paths of both workers return 0xFFFFFFFE
///   [OFW-4.93 lv1 a:0x2FB97C-0x2FB984] [OFW-4.93 lv1 a:0x318920-0x318928].
/// - The handler passes its caller's stack cells as these pointers
///   [OFW-4.93 lv1 a:0x31AC1C-0x31AC64] [OFW-4.93 lv1 a:0x31A360-0x31A3AC]
///   [OFW-4.93 lv1 a:0x31A794-0x31A7EC] [OFW-4.93 lv1 a:0x31A738-0x31A790],
///   and the caller copies the cells to a block at r13 - 28544
///   [OFW-4.93 lv1 a:0x31AC68-0x31ACA4].
pub const CONSTRUCT_LOGICAL_SPE_WORKERS: &[ConstructLogicalSpeWorker] = &[
    ConstructLogicalSpeWorker {
        firmware: "4.93",
        spe_type: LOGICAL_SPE_TYPE_0,
        worker: 0x2FB734,
    },
    ConstructLogicalSpeWorker {
        firmware: "4.93",
        spe_type: LOGICAL_SPE_TYPE_1,
        worker: 0x31588C,
    },
    ConstructLogicalSpeWorker {
        firmware: "4.93",
        spe_type: LOGICAL_SPE_TYPE_2,
        worker: 0x3186CC,
    },
];

/// The worker for the SPE type `spe_type` at the firmware version
/// `firmware`, or `None` when the handler has no worker for that type or
/// no lv1 image read shows the handler.
pub fn construct_logical_spe_worker(
    firmware: &str,
    spe_type: u64,
) -> Option<&'static ConstructLogicalSpeWorker> {
    CONSTRUCT_LOGICAL_SPE_WORKERS
        .iter()
        .find(|worker| worker.firmware == firmware && worker.spe_type == spe_type)
}

/// The doubleword at +192 and at +184 of a type 0 SPE after
/// `construct_logical_spe`. It is [`ENABLE_LOGICAL_SPE_STATE`], so the
/// handler of `enable_logical_spe` accepts a type 0 SPE.
///
/// The type 0 worker gives this value twice to 0x2FB284
/// [OFW-4.93 lv1 a:0x2FB7B8-0x2FB7D8]. 0x2FB284 gives both values to
/// 0x2FA614 [OFW-4.93 lv1 a:0x2FB294-0x2FB2BC], which stores them at +192
/// and +184 [OFW-4.93 lv1 a:0x2FA638-0x2FA6B4].
pub const LOGICAL_SPE_TYPE_0_STATE: u64 = 0x0001_0000_0000_0000;

/// The size in bytes of the area that lv1 creates for a type 1 SPE
/// [OFW-4.93 lv1 a:0x2FED4C]: 512 KB.
pub const LOGICAL_SPE_AREA_SIZE: u64 = 0x8_0000;

/// The offset in the area of the problem state area
/// [OFW-4.93 lv1 a:0x315CC4].
pub const LOGICAL_SPE_PROBLEM_OFFSET: u64 = 0x4_0000;

/// The offset in the area of the priv2 area [OFW-4.93 lv1 a:0x315CD0].
pub const LOGICAL_SPE_PRIV2_OFFSET: u64 = 0x6_0000;

/// The r3 of `write_htab_entry` for a valid entry whose page lies in a
/// shadow page and is larger than it: `LV1_ACCESS_VIOLATION` (-5), with
/// r6 marked.
///
/// The translation compares the shadow page's shift at +184 with the
/// page's [OFW-4.93 lv1 a:0x2FF7C0-0x2FF7D8], and returns the code
/// 0x997997D2B58E3C02 [OFW-4.93 lv1 a:0x2FF824]. The handler gives this
/// r3 for that code [OFW-4.93 lv1 a:0x2ED5C4-0x2ED5DC]
/// [OFW-4.93 lv1 a:0x2ED60C-0x2ED618].
pub const WRITE_HTAB_SHADOW_PAGE_SIZE_R3: u64 = 0x0000_0008_FFFF_FFFB;

/// The r3 of `write_htab_entry` for a valid entry whose page lies in a
/// shadow page and that is not read only:
/// `LV1_ACCESS_VIOLATION` (-5), zero-extended.
///
/// The translation tests the writer's read only flag
/// [OFW-4.93 lv1 a:0x2FF7C4] [OFW-4.93 lv1 a:0x2FF7E0], and returns the
/// code 0x997997D2B58E3C03 for a flag of 0
/// [OFW-4.93 lv1 a:0x2FF82C-0x2FF838]. The handler gives this r3 for that
/// code [OFW-4.93 lv1 a:0x2ED5E0-0x2ED604]. See
/// [`super::page_table::read_only`] for the flag.
pub const WRITE_HTAB_SHADOW_WRITABLE_R3: u64 = zero_extended(LV1_ACCESS_VIOLATION);

/// The r3 of `write_htab_entry` for a valid entry whose page lies in the
/// area or the shadow page of a destroyed type 1 SPE:
/// `LV1_ACCESS_VIOLATION` (-5), zero-extended.
///
/// The teardown of each region calls 0x2D0778
/// [OFW-4.93 lv1 a:0x2FF310] [OFW-4.93 lv1 a:0x2FF454]. 0x2D0778 kills a
/// live region with 0x2D066C [OFW-4.93 lv1 a:0x2D07A0-0x2D07D0]
/// [OFW-4.93 lv1 a:0x2D0824]. 0x2D066C does these steps:
/// - It sets the dead byte at +164 to 1 [OFW-4.93 lv1 a:0x2D06C4]. A
///   region whose byte is already 1 is not killed again
///   [OFW-4.93 lv1 a:0x2D068C-0x2D0694].
/// - It clears the region that a region map holds at the region's
///   address, and the map entry stays
///   [OFW-4.93 lv1 a:0x2D06FC-0x2D0710] [OFW-4.93 lv1 a:0x2CF208-0x2CF234].
///
/// The writer's region lookup then returns the code 0x997997D2B58E3C01
/// on each of its paths:
/// - A cached entry that holds no region
///   [OFW-4.93 lv1 a:0x2D25A4-0x2D25AC] [OFW-4.93 lv1 a:0x2D2704-0x2D2718].
/// - An address whose region map entry holds no region or a dead
///   region: the map read returns 0 for both
///   [OFW-4.93 lv1 a:0x2CE614-0x2CE62C] [OFW-4.93 lv1 a:0x2CE6AC-0x2CE6DC]
///   [OFW-4.93 lv1 a:0x2D262C-0x2D2638] [OFW-4.93 lv1 a:0x2D26E4-0x2D26FC].
/// - An entry that holds the dead region. The translation of each
///   region class calls the live check first, and returns the code for
///   a dead region [OFW-4.93 lv1 a:0x2FF78C-0x2FF7B8]
///   [OFW-4.93 lv1 a:0x2FF81C] [OFW-4.93 lv1 a:0x2FF15C-0x2FF198].
///
/// The live check returns the byte at +164 xor 1
/// [OFW-4.93 lv1 a:0x2FF384-0x2FF38C] [OFW-4.93 lv1 a:0x2FECD0-0x2FECD8].
/// It is slot +16 of the method table that holds each translation at
/// slot +24 [OFW-4.93 lv1 a:0x3628D8-0x3628E7]
/// [OFW-4.93 lv1 a:0x362928-0x362937], and 0x2D0778 calls the same slot.
/// The handler gives this r3 for the code
/// [OFW-4.93 lv1 a:0x2ED55C-0x2ED574] [OFW-4.93 lv1 a:0x2ED5FC-0x2ED604].
/// The lookup runs before the translation checks the page's size and the
/// read only flag. So this r3 holds for each flag and for each page size
/// that passes the writer's large page checks. Those checks run before
/// the lookup [OFW-4.93 lv1 a:0x2D36EC] [OFW-4.93 lv1 a:0x2D38D8-0x2D3938].
pub const WRITE_HTAB_DEAD_SPE_REGION_R3: u64 = zero_extended(LV1_ACCESS_VIOLATION);

/// The handler of hypercall 78 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeIrqOutletHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `get_spe_irq_outlet` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 78 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const SPE_IRQ_OUTLET_HANDLERS: &[SpeIrqOutletHandler] = &[SpeIrqOutletHandler {
    firmware: "4.93",
    handler: 0x2FC968,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn spe_irq_outlet_handler(firmware: &str) -> Option<&'static SpeIrqOutletHandler> {
    SPE_IRQ_OUTLET_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The number of interrupt classes, each with one irq outlet. The worker
/// of `get_spe_irq_outlet` refuses a class above 2
/// [OFW-4.93 lv1 a:0x2FC738], and the type 1 worker makes three outlets
/// [OFW-4.93 lv1 a:0x315AE0-0x315AE8].
pub const SPE_IRQ_CLASSES: usize = 3;

/// The handler of hypercall 64 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeTransitionNotifierHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `set_spe_transition_notifier` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 64 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const SPE_TRANSITION_NOTIFIER_HANDLERS: &[SpeTransitionNotifierHandler] =
    &[SpeTransitionNotifierHandler {
        firmware: "4.93",
        handler: 0x2FCF68,
    }];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn spe_transition_notifier_handler(
    firmware: &str,
) -> Option<&'static SpeTransitionNotifierHandler> {
    SPE_TRANSITION_NOTIFIER_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The handler of hypercall 138 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeRunTimeoutHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `logical_spu_set_run_timeout` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 138 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const SPE_RUN_TIMEOUT_HANDLERS: &[SpeRunTimeoutHandler] = &[SpeRunTimeoutHandler {
    firmware: "4.93",
    handler: 0x31BD54,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn spe_run_timeout_handler(firmware: &str) -> Option<&'static SpeRunTimeoutHandler> {
    SPE_RUN_TIMEOUT_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `logical_spu_set_run_timeout` for an r3 that names an object
/// of another class: `LV1_NO_ENTRY` (-6), marked with bit 0 for r3.
///
/// The worker checks that the object's class doubleword at +48 is the
/// class in its TOC slot [OFW-4.93 lv1 a:0x31BC50-0x31BC5C]. A failed
/// check returns this value [OFW-4.93 lv1 a:0x31BC60-0x31BC6C]. The
/// handler returns the worker's r3 and writes no return slot
/// [OFW-4.93 lv1 a:0x31BD54-0x31BE50].
pub const SPE_RUN_TIMEOUT_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The handler of hypercall 207 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnableLogicalSpeHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `enable_logical_spe` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 207 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
///
/// The handler [OFW-4.93 lv1 a:0x2FD394] does these steps in this order:
/// 1. It looks up r3 in the partition's object table
///    [OFW-4.93 lv1 a:0x2FD420-0x2FD534].
/// 2. It checks that the object's class doubleword at +48 is the SPE
///    class in the TOC slot at r2 - 4704
///    [OFW-4.93 lv1 a:0x2FD538-0x2FD544]. That slot holds the class that
///    the SPE constructor loads from the TOC slot at r2 - 5008
///    [OFW-4.93 lv1 a:0x2FA634] and stores at +48
///    [OFW-4.93 lv1 a:0x2CC6A8]: the two slots hold the same value
///    [OFW-4.93 lv1 a:0x358DD8-0x358DDC] [OFW-4.93 lv1 a:0x358CA8-0x358CAC].
/// 3. It checks that the doubleword at +192 of the SPE is
///    [`ENABLE_LOGICAL_SPE_STATE`] [OFW-4.93 lv1 a:0x2FD63C-0x2FD64C].
/// 4. It gives r4 to the method in the TOC slot at r2 - 4656, and returns
///    the method's r3 [OFW-4.93 lv1 a:0x2FD658-0x2FD67C].
///
/// A failed step returns [`ENABLE_LOGICAL_SPE_NO_ENTRY_R3`]. The handler
/// returns the r3 that it builds in r31 [OFW-4.93 lv1 a:0x2FD5BC], and
/// writes no return slot. The vector's entry zeroes the slots
/// [OFW-4.93 lv1 a:0x0C08]. So r4 to r10 return 0.
pub const ENABLE_LOGICAL_SPE_HANDLERS: &[EnableLogicalSpeHandler] = &[EnableLogicalSpeHandler {
    firmware: "4.93",
    handler: 0x2FD394,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn enable_logical_spe_handler(firmware: &str) -> Option<&'static EnableLogicalSpeHandler> {
    ENABLE_LOGICAL_SPE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The doubleword at +192 of a type 1 SPE.
///
/// The type 1 worker gives the SPE constructor this value in r7
/// [OFW-4.93 lv1 a:0x315928-0x315948]. The constructor stores r7 at +192
/// [OFW-4.93 lv1 a:0x2FA638] [OFW-4.93 lv1 a:0x2FA6B4].
pub const LOGICAL_SPE_TYPE_1_STATE: u64 = 0x0002_0000_0000_0000;

/// The doubleword at +192 that `enable_logical_spe` requires of an SPE
/// [OFW-4.93 lv1 a:0x2FD63C-0x2FD64C].
pub const ENABLE_LOGICAL_SPE_STATE: u64 = 0x0001_0000_0000_0000;

/// The r3 of `enable_logical_spe` for a failed step of its handler:
/// `LV1_NO_ENTRY` (-6), marked with bit 0 for r3
/// [OFW-4.93 lv1 a:0x2FD548-0x2FD554].
pub const ENABLE_LOGICAL_SPE_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The handler of hypercall 54 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DestructLogicalSpeHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `destruct_logical_spe` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 54 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]). The handler
/// [OFW-4.93 lv1 a:0x2FD878] calls the worker [OFW-4.93 lv1 a:0x2FD684],
/// which does these steps in this order:
/// 1. It looks up r3 in the partition's object table
///    [OFW-4.93 lv1 a:0x2FD6A4-0x2FD7A8].
/// 2. It checks that the object's class doubleword at +48 is the SPE
///    class in the TOC slot at r2 - 4704
///    [OFW-4.93 lv1 a:0x2FD7B4-0x2FD7C0], as hypercall 207 does.
/// 3. It gives the destroy method [OFW-4.93 lv1 a:0x2FB018] to the helper
///    [OFW-4.93 lv1 a:0x2F999C], which takes the SPE's lock and returns
///    the method's r3 [OFW-4.93 lv1 a:0x2FD840-0x2FD874]
///    [OFW-4.93 lv1 a:0x2F9AB0-0x2F9B44]. When the doubleword at +184
///    holds [`DESTRUCT_LOGICAL_SPE_BUSY_BIT`], the helper returns
///    [`DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3`] and does not call the method
///    [OFW-4.93 lv1 a:0x2F9B48-0x2F9B58]
///    [OFW-4.93 lv1 a:0x2F9C90-0x2F9CA0].
///
/// The destroy method returns 0 [OFW-4.93 lv1 a:0x2FB018-0x2FB1C0]. In
/// it, a type 1 SPE's teardown [OFW-4.93 lv1 a:0x315D7C] clears the
/// SPE's transition notifier and drops its port reference
/// [OFW-4.93 lv1 a:0x315DD0-0x315DE4]. The method then releases the
/// SPE's id [OFW-4.93 lv1 a:0x2FB168-0x2FB178], and destroys the SPE's
/// three irq outlets with the function of hypercall 121
/// [OFW-4.93 lv1 a:0x2FB17C-0x2FB194].
///
/// No read gives these other steps of the method:
/// - Before and after the teardown, it calls each entry of the SPE's list
///   at +88, with the codes 2 and 3 [OFW-4.93 lv1 a:0x2FB03C-0x2FB114].
/// - It drops the reference at +176 [OFW-4.93 lv1 a:0x2FB150-0x2FB164].
/// - The type 1 teardown passes the objects at +408 and +416 to two
///   functions and clears both slots. When the object at +104 is not 0,
///   it passes that object to two more functions and then calls a third
///   with 1 [OFW-4.93 lv1 a:0x315E0C-0x315E40]. The two objects are the
///   regions that the construct built at +408 [OFW-4.93 lv1 a:0x3159EC-0x3159F4]
///   and +416 [OFW-4.93 lv1 a:0x3159FC-0x315A08]. The teardown of +416
///   passes the region's doublewords at +176 and +168 to a function that
///   no read covers [OFW-4.93 lv1 a:0x2FF45C-0x2FF46C].
///
/// A failed step returns [`DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3`]. The
/// handler writes no return slot, and the vector's entry zeroes the slots
/// [OFW-4.93 lv1 a:0x0C08]. So r4 to r10 return 0.
pub const DESTRUCT_LOGICAL_SPE_HANDLERS: &[DestructLogicalSpeHandler] =
    &[DestructLogicalSpeHandler {
        firmware: "4.93",
        handler: 0x2FD878,
    }];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn destruct_logical_spe_handler(firmware: &str) -> Option<&'static DestructLogicalSpeHandler> {
    DESTRUCT_LOGICAL_SPE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `destruct_logical_spe` for a failed step of its handler:
/// `LV1_NO_ENTRY` (-6), marked with bit 0 for r3
/// [OFW-4.93 lv1 a:0x2FD7C4-0x2FD7E8].
pub const DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The bit of the doubleword at +184 of an SPE that makes the helper of
/// `destruct_logical_spe` return [`DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3`]
/// [OFW-4.93 lv1 a:0x2F9B48-0x2F9B58]. A type 1 SPE's teardown sets it
/// [OFW-4.93 lv1 a:0x315DE8-0x315DFC].
pub const DESTRUCT_LOGICAL_SPE_BUSY_BIT: u64 = 0x0000_0010_0000_0000;

/// The mask bits that `set_spe_transition_notifier` accepts for a type 1
/// SPE: the type 1 worker sets the doubleword at +160 of the SPE to 7
/// [OFW-4.93 lv1 a:0x3159C4-0x3159CC].
pub const LOGICAL_SPE_TYPE_1_TRANSITION_MASK: u64 = 0b111;

/// The r3 of `set_spe_transition_notifier` for a mask with a bit that the
/// SPE does not accept: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r4
/// marked [OFW-4.93 lv1 a:0x2FA4FC-0x2FA52C].
pub const SET_SPE_TRANSITION_NOTIFIER_MASK_R3: u64 = 0x0000_0002_FFFF_FFEF;

/// The r3 of `set_spe_transition_notifier` for an r3 that names an object
/// of another class: `LV1_NO_ENTRY` (-6), marked with bit 0 for r3.
///
/// The worker looks up r3 in the partition's object table and checks
/// that the object's class doubleword at +48 is the SPE class
/// [OFW-4.93 lv1 a:0x2FCBD4-0x2FCBE0]. A failed check returns this value
/// [OFW-4.93 lv1 a:0x2FCBE4-0x2FCBF0]. The handler writes no return slot
/// [OFW-4.93 lv1 a:0x2FD070], and the vector's entry zeroes the slots
/// [OFW-4.93 lv1 a:0x0C08].
pub const SET_SPE_TRANSITION_NOTIFIER_SPE_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `set_spe_transition_notifier` for a nonzero r5 that names no
/// event receive port: `LV1_NO_ENTRY` (-6), marked with bit 2 for r5.
///
/// The worker checks that the object's class doubleword at +48 is the
/// class in the TOC slot at r2 - 4688 [OFW-4.93 lv1 a:0x2FCD68-0x2FCD74].
/// That slot holds the class of a port and of an irq outlet
/// [OFW-4.93 lv1 a:0x358DE8] [OFW-4.93 lv1 a:0x3580D8]. The worker then
/// checks that the byte at +148 is not 0
/// [OFW-4.93 lv1 a:0x2FCDE4-0x2FCE0C] and that the doubleword at +136 is
/// the word in the TOC slot at r2 - 4680
/// [OFW-4.93 lv1 a:0x2FCE28-0x2FCE34]. That slot holds the port's word
/// [OFW-4.93 lv1 a:0x358DF0], which no irq outlet holds; see
/// [`super::io_irq_outlet`]. A failed check returns this value
/// [OFW-4.93 lv1 a:0x2FCD78-0x2FCD88].
pub const SET_SPE_TRANSITION_NOTIFIER_PORT_NO_ENTRY_R3: u64 = 0x0000_0004_FFFF_FFFA;

/// The handler of hypercall 61 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeInterruptMaskHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `set_spe_interrupt_mask` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 61 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const SPE_INTERRUPT_MASK_HANDLERS: &[SpeInterruptMaskHandler] = &[SpeInterruptMaskHandler {
    firmware: "4.93",
    handler: 0x2FE570,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn spe_interrupt_mask_handler(firmware: &str) -> Option<&'static SpeInterruptMaskHandler> {
    SPE_INTERRUPT_MASK_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The mask bits that `set_spe_interrupt_mask` keeps for each interrupt
/// class, by class.
///
/// The method of the call ANDs the mask with the class's entry of the
/// table [OFW-4.93 lv1 a:0x329A98-0x329AAC] in the TOC slot at r2 - 5016
/// [OFW-4.93 lv1 a:0x358CA0]. So lv1 clears bits 0x0000000100000000 and
/// 0x8 of a class 0 mask, and keeps each bit of a class 1 or 2 mask. The
/// capture `lv1_spe_interrupt_mask_table` reads the same table and slot in
/// the reference console's lv1.
pub const SPE_INTERRUPT_CLASS_MASKS: [u64; SPE_IRQ_CLASSES] =
    [0xFFFF_FFFE_FFFF_FFF7, u64::MAX, u64::MAX];

/// The r3 of `set_spe_interrupt_mask` for a class above 2:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r4 marked
/// [OFW-4.93 lv1 a:0x2FE340] [OFW-4.93 lv1 a:0x2FE36C]
/// [OFW-4.93 lv1 a:0x2FE500-0x2FE510].
pub const SET_SPE_INTERRUPT_MASK_CLASS_R3: u64 = 0x0000_0002_FFFF_FFEF;

/// The r3 of `set_spe_interrupt_mask` for an r3 that names an object of
/// another class: `LV1_NO_ENTRY` (-6), marked with bit 0 for r3.
///
/// The worker looks up r3 in the partition's object table and checks
/// that the object's class doubleword at +48 is the SPE class, as
/// hypercall 207 does [OFW-4.93 lv1 a:0x2FE370-0x2FE494]. A failed check
/// returns this value [OFW-4.93 lv1 a:0x2FE498-0x2FE4A4]. The handler
/// keeps the worker's r3 [OFW-4.93 lv1 a:0x2FE614] and writes no return
/// slot [OFW-4.93 lv1 a:0x2FE570-0x2FE694], and the vector's entry zeroes
/// the slots [OFW-4.93 lv1 a:0x0C08].
pub const SET_SPE_INTERRUPT_MASK_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The handler of hypercall 66 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearSpeInterruptStatusHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `clear_spe_interrupt_status` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 66 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]). The handler
/// [OFW-4.93 lv1 a:0x2FE208] gives r3 to r6 to the worker
/// [OFW-4.93 lv1 a:0x2FE2A0-0x2FE2B0], which does these steps in this
/// order:
/// 1. It checks that the class in r4 is 2 or less, before it reads r3
///    [OFW-4.93 lv1 a:0x2FDFC8] [OFW-4.93 lv1 a:0x2FDFFC]. A class above
///    2 returns [`CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3`].
/// 2. It looks up r3 in the partition's object table, and checks that the
///    object's class doubleword at +48 is the SPE class in the TOC slot at
///    r2 - 4704 [OFW-4.93 lv1 a:0x2FE000-0x2FE124], as hypercall 207
///    does. A failed step returns
///    [`CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3`].
/// 3. It gives the clear method in the TOC slot at r2 - 4624 to the
///    helper of hypercall 54 [OFW-4.93 lv1 a:0x2FE1C4-0x2FE204], which
///    takes the SPE's lock and returns the method's r3.
///
/// The method [OFW-4.93 lv1 a:0x2FA2B0] returns 0 on each path
/// [OFW-4.93 lv1 a:0x2FA314-0x2FA324]. It acts only when the doubleword
/// at +184 of the SPE holds [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`]
/// [OFW-4.93 lv1 a:0x2FA2C0-0x2FA2D8]. Then it gives r5, ANDed with the
/// class's entry of [`SPE_INTERRUPT_CLASS_MASKS`], to the class's
/// interrupt object [OFW-4.93 lv1 a:0x2FA2E4-0x2FA310]. Before that, for
/// class 1 with bit 0x2 of r5 set, it stores r6 ANDed with 0x4E40_0000 at
/// +1552 of the objects that the SPE's +112 leads to
/// [OFW-4.93 lv1 a:0x2FA2DC-0x2FA2E0] [OFW-4.93 lv1 a:0x2FA328-0x2FA358].
///
/// The handler writes no return slot, and the vector's entry zeroes the
/// slots [OFW-4.93 lv1 a:0x0C08]. So r4 to r10 return 0.
pub const CLEAR_SPE_INTERRUPT_STATUS_HANDLERS: &[ClearSpeInterruptStatusHandler] =
    &[ClearSpeInterruptStatusHandler {
        firmware: "4.93",
        handler: 0x2FE208,
    }];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn clear_spe_interrupt_status_handler(
    firmware: &str,
) -> Option<&'static ClearSpeInterruptStatusHandler> {
    CLEAR_SPE_INTERRUPT_STATUS_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `clear_spe_interrupt_status` for a class above 2:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r4 marked
/// [OFW-4.93 lv1 a:0x2FE194-0x2FE1A4].
pub const CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3: u64 = 0x0000_0002_FFFF_FFEF;

/// The r3 of `clear_spe_interrupt_status` for an r3 that names no SPE:
/// `LV1_NO_ENTRY` (-6), marked with bit 0 for r3
/// [OFW-4.93 lv1 a:0x2FE128-0x2FE134].
pub const CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The bit of the doubleword at +184 of an SPE without which the method
/// of `clear_spe_interrupt_status` changes nothing
/// [OFW-4.93 lv1 a:0x2FA2C0-0x2FA2D8].
pub const CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT: u64 = 0x0000_0001_0000_0000;

/// The doubleword at +184 of a type 1 SPE after `construct_logical_spe`.
///
/// The type 1 worker gives the SPE constructor this value in r8, as it
/// gives [`LOGICAL_SPE_TYPE_1_STATE`] in r7
/// [OFW-4.93 lv1 a:0x315928-0x315948]. The constructor stores r8 at +184
/// [OFW-4.93 lv1 a:0x2FA64C] [OFW-4.93 lv1 a:0x2FA6AC].
pub const LOGICAL_SPE_TYPE_1_FLAGS: u64 = 0x0002_0000_0000_0000;

/// The doubleword at +184 of a type 1 SPE after its start method.
///
/// The worker of hypercall 99 calls the method
/// [OFW-4.93 lv1 a:0x31C43C-0x31C460]. The method acts only on an SPE
/// that holds [`LOGICAL_SPE_TYPE_1_FLAGS`]
/// [OFW-4.93 lv1 a:0x3156CC-0x315710], and copies the 72-byte request to
/// +424 [OFW-4.93 lv1 a:0x315760-0x315768]. Before it stores this value,
/// it puts the SPE on a run list of the SPE scheduler
/// [OFW-4.93 lv1 a:0x317B24-0x317B40]. The request kind picks the list:
/// - kind 1 to 3: the first list [OFW-4.93 lv1 a:0x31576C-0x315794].
/// - kind 0: the second list [OFW-4.93 lv1 a:0x31582C-0x315854].
/// - another kind: no list [OFW-4.93 lv1 a:0x315778-0x315780].
///
/// Then the method gives this value to the writer of +184
/// [OFW-4.93 lv1 a:0x3157A4-0x3157B8], which stores it
/// [OFW-4.93 lv1 a:0x2F9738-0x2F9740], and calls the scheduler
/// [OFW-4.93 lv1 a:0x31580C].
pub const LOGICAL_SPE_TYPE_1_STARTED_FLAGS: u64 = 0x0002_0002_0000_0000;

/// The doubleword at +184 of a type 1 SPE that the SPE scheduler runs.
///
/// The scheduler takes the SPE from one of its two run lists
/// [OFW-4.93 lv1 a:0x317CC0-0x317CE4] [OFW-4.93 lv1 a:0x31808C-0x318098]
/// and calls the function that stores this value
/// [OFW-4.93 lv1 a:0x317FBC-0x317FC4] [OFW-4.93 lv1 a:0x3164CC-0x3164E0].
/// Only the start method adds to those lists [OFW-4.93 lv1 a:0x315794]
/// [OFW-4.93 lv1 a:0x315854] [OFW-4.93 lv1 a:0x317A08-0x317B50].
pub const LOGICAL_SPE_TYPE_1_RUNNING_FLAGS: u64 = 0x0002_0003_0000_0000;

/// One `construct_logical_spe` call of the GameOS kernel, with the spe id
/// and the outlet ids that lv1 gave its SPE on the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsSpeCall {
    /// The address of the call's `sc`.
    pub sc: u64,
    /// The SPE type that the call passes in r9.
    pub spe_type: u64,
    /// The spe id in r9 of lv1's answer.
    pub id: u64,
    /// The id of the irq outlet of each interrupt class, by class.
    pub outlets: [u64; SPE_IRQ_CLASSES],
}

/// The `construct_logical_spe` calls of the GameOS kernel's boot at one
/// firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsSpeCalls {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// Each call.
    pub calls: &'static [GameOsSpeCall],
}

/// The console capture of the 4.93 kernel's boot logical SPE object.
///
/// The path is relative to the workspace root. Its README gives the
/// method and the kernel addresses.
pub const LOGICAL_SPE_OBJECT_CAPTURE: &str = "tests/micro/lv2_logical_spe_object";

/// The spe id and the outlet ids of each `construct_logical_spe` call of
/// the GameOS kernel's boot, for each firmware that a source gives the
/// ids for.
///
/// The partition's other objects decide each id, so no image read gives
/// it. The capture [`LOGICAL_SPE_OBJECT_CAPTURE`] reads the ids of the
/// 4.93 kernel's boot call [OFW-4.93 lv2_kernel a:0x800000000004f188],
/// which passes type 1. The kernel keeps the outlet ids that
/// `get_spe_irq_outlet` returns for classes 0 to 2
/// [OFW-4.93 lv2_kernel a:0x800000000004f1e4-0x800000000004f210].
pub const GAME_OS_SPE_CALLS: &[GameOsSpeCalls] = &[GameOsSpeCalls {
    firmware: "4.93",
    calls: &[GameOsSpeCall {
        sc: 0x8000_0000_0004_f188,
        spe_type: LOGICAL_SPE_TYPE_1,
        id: 11,
        outlets: [13, 14, 15],
    }],
}];

/// The kernel's call at the `sc` address `sc` at the firmware version
/// `firmware`, or `None` when no source gives its spe id.
pub fn game_os_spe_call(firmware: &str, sc: u64) -> Option<&'static GameOsSpeCall> {
    GAME_OS_SPE_CALLS
        .iter()
        .find(|calls| calls.firmware == firmware)?
        .calls
        .iter()
        .find(|call| call.sc == sc)
}

/// The kernel's call that got the spe id `id` at the firmware version
/// `firmware`, or `None` when no source gives that id.
pub fn game_os_spe_by_id(firmware: &str, id: u64) -> Option<&'static GameOsSpeCall> {
    GAME_OS_SPE_CALLS
        .iter()
        .find(|calls| calls.firmware == firmware)?
        .calls
        .iter()
        .find(|call| call.id == id)
}

#[cfg(test)]
#[path = "tests/spe_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/spe_irq_outlet_tests.rs"]
mod irq_outlet_tests;

#[cfg(test)]
#[path = "tests/spe_transition_notifier_tests.rs"]
mod transition_notifier_tests;

#[cfg(test)]
#[path = "tests/spe_run_timeout_tests.rs"]
mod run_timeout_tests;

#[cfg(test)]
#[path = "tests/spe_interrupt_mask_tests.rs"]
mod interrupt_mask_tests;

#[cfg(test)]
#[path = "tests/spe_enable_tests.rs"]
mod enable_tests;

#[cfg(test)]
#[path = "tests/spe_destruct_tests.rs"]
mod destruct_tests;

#[cfg(test)]
#[path = "tests/spe_clear_status_tests.rs"]
mod clear_status_tests;

#[cfg(test)]
#[path = "tests/spe_interrupt_mask_console_tests.rs"]
mod interrupt_mask_console_tests;

#[cfg(test)]
#[path = "tests/spe_construct_worker_tests.rs"]
mod construct_worker_tests;
