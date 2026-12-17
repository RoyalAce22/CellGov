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
//!   [`LOGICAL_SPE_TYPE_0_STATE`], [`LOGICAL_SPE_TYPE_2_STATE`], and the
//!   area from
//!   [`LOGICAL_SPE_AREA_SIZE`].
//! - The shadow page in `write_htab_entry` (1):
//!   [`WRITE_HTAB_SHADOW_PAGE_SIZE_R3`],
//!   [`WRITE_HTAB_SHADOW_WRITABLE_R3`] and
//!   [`WRITE_HTAB_DEAD_SPE_REGION_R3`].
//! - `get_spe_irq_outlet` (78): [`SPE_IRQ_OUTLET_HANDLERS`] and
//!   [`SPE_IRQ_CLASSES`].
//! - `set_spe_transition_notifier` (64):
//!   [`SPE_TRANSITION_NOTIFIER_HANDLERS`], [`SPE_CALL_BUSY_BITS`],
//!   [`logical_spe_constructed_flags`],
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
//!   [`GAME_OS_SPE_CALLS`], from [`LOGICAL_SPE_OBJECT_CAPTURE`] and
//!   [`LOGICAL_SPE_TYPE_0_CAPTURE`].
//!
//! The facts come from the 4.93 `lv1.self` and `lv2_kernel.self`, read
//! with `cellgov dev disasm`, and from console captures. The item docs
//! keep the firmware readings behind each value, with these conventions:
//! - `+N` is the byte offset N in an object.
//! - An r3 "with rN marked" has the bit of argument register rN in its
//!   high word: bit 32 for r3, bit 33 for r4 and bit 34 for r5.
//! - "The vector's entry" is the entry of lv1's hypercall vector, which
//!   zeroes the return slots before the handler runs.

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
///
/// # Constructing a logical SPE
///
/// The handler of `construct_logical_spe` (hypercall 57)
/// [OFW-4.93 lv1 a:0x31AB6C] gives r3 to r9 and the addresses of six stack
/// slots to the worker [OFW-4.93 lv1 a:0x31AC64]. It then copies the six
/// slots to the return slots of r4 to r9
/// [OFW-4.93 lv1 a:0x31AC68-0x31ACA4], and returns the worker's r3
/// [OFW-4.93 lv1 a:0x31AD08]. It copies the slots on each path, and a path
/// that fails leaves some slots unwritten. So r4 to r9 of a failed call
/// are stack values that no source gives. The handler writes no return
/// slot of r10, and the vector's entry zeroes the slots
/// [OFW-4.93 lv1 a:0x0C08]. So r10 returns 0.
///
/// The worker [OFW-4.93 lv1 a:0x31A34C] makes these checks in this order:
///
/// 1. Each page shift in r3 to r7 is 12 to 61. The first that is not
///    returns `LV1_ILLEGAL_PARAMETER_VALUE` (-17), marked with bit 0 to 4
///    of the high word for r3 to r7
///    [OFW-4.93 lv1 a:0x31A35C-0x31A3E0] [OFW-4.93 lv1 a:0x31A5D4-0x31A634].
/// 2. Each page shift is 48 or less. A larger one returns
///    `LV1_RESOURCE_SHORTAGE` (-2), zero-extended
///    [OFW-4.93 lv1 a:0x31A3E4-0x31A45C].
/// 3. r8 names a virtual address space in the partition's object table.
///    A failed lookup returns `LV1_NO_ENTRY` (-6), marked with bit 5
///    [OFW-4.93 lv1 a:0x31A460-0x31A598] [OFW-4.93 lv1 a:0x31A668-0x31A674].
/// 4. It stores 0 in the slot of r7 [OFW-4.93 lv1 a:0x31A688-0x31A68C].
/// 5. It selects a worker by the SPE type in r9: type 0
///    [OFW-4.93 lv1 a:0x31A7EC], type 1 [OFW-4.93 lv1 a:0x31A72C] or
///    type 2 [OFW-4.93 lv1 a:0x31A790]. Another type returns
///    `LV1_ILLEGAL_PARAMETER_VALUE`, marked with bit 6
///    [OFW-4.93 lv1 a:0x31A6A4-0x31A6B4].
///
/// Before the type 1 and type 2 workers, the worker returns a nonzero
/// status of the function [OFW-4.93 lv1 a:0x31D7D8]
/// [OFW-4.93 lv1 a:0x31A678-0x31A680] [OFW-4.93 lv1 a:0x31A6B8-0x31A6BC]
/// [OFW-4.93 lv1 a:0x31A730-0x31A734]. Type 1 also needs a flag of lv1's,
/// else it returns `LV1_CONDITION_NOT_SATISFIED` (-16), zero-extended
/// [OFW-4.93 lv1 a:0x31A6C0-0x31A6D0] [OFW-4.93 lv1 a:0x31A7F0-0x31A7F8].
/// The worker gives the type worker the partition, r8, the page shift of
/// r7 and five of the slots [OFW-4.93 lv1 a:0x31A6D4-0x31A72C].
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
///   [OFW-4.93 lv1 a:0x318854]. The type 0 worker constructs each
///   160-byte object as an irq outlet [OFW-4.93 lv1 a:0x2FB90C], so each
///   takes an id; see [`SPE_IRQ_OUTLET_HANDLERS`].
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
/// - The capture [`LOGICAL_SPE_TYPE_0_CAPTURE`] shows where a type 0
///   call returns the values. Each is in the register of the type 1
///   answer below:
///   - r4: the area + 0x60000;
///   - r5: the area + 0x40000;
///   - r6: the area;
///   - r7: 0;
///   - r8: the second area;
///   - r9: the id.
///
///   The area takes a value of the partition's region counter, and the
///   second area takes the next value, as the type 1 regions do.
///
/// # The type 1 worker
///
/// The type 1 worker [OFW-4.93 lv1 a:0x31588C] does these steps:
///
/// 1. It returns `LV1_DENIED_BY_POLICY` (-4), zero-extended, when a flag
///    of lv1's is 0
///    [OFW-4.93 lv1 a:0x3158F8-0x315904] [OFW-4.93 lv1 a:0x315BF8-0x315C04].
/// 2. It allocates a 592-byte SPE object [OFW-4.93 lv1 a:0x31590C-0x315924]
///    and constructs it [OFW-4.93 lv1 a:0x315948]. The constructor calls
///    the object constructor [OFW-4.93 lv1 a:0x2FA650]. So the object's
///    id at +72 is the first free id of the partition's object table; see
///    `lv1::event_port`.
/// 3. It creates the SPE's area [OFW-4.93 lv1 a:0x3159EC]: a region of
///    `LOGICAL_SPE_AREA_SIZE` bytes in 4 KB pages
///    [OFW-4.93 lv1 a:0x2FED4C-0x2FED58].
/// 4. It creates the shadow page [OFW-4.93 lv1 a:0x3159F8-0x3159FC]: a
///    region of 2^p bytes in 2^p-byte pages, where p is the page shift of
///    r7 [OFW-4.93 lv1 a:0x2FF554-0x2FF580].
/// 5. It writes the slots and returns 0
///    [OFW-4.93 lv1 a:0x315CB0-0x315CE4] [OFW-4.93 lv1 a:0x315D3C]:
///    - r4 is the area's address plus `LOGICAL_SPE_PRIV2_OFFSET`;
///    - r5 is the area's address plus `LOGICAL_SPE_PROBLEM_OFFSET`;
///    - r6 is the area's address: the local store;
///    - r8 is the shadow page's address;
///    - r9 is the object's id.
///
/// A failed allocation in the type 1 worker returns
/// `LV1_RESOURCE_SHORTAGE`, zero-extended [OFW-4.93 lv1 a:0x315B28-0x315B30].
/// A nonzero status of the constructor [OFW-4.93 lv1 a:0x3159D4-0x3159E4]
/// and a region that lv1 cannot create [OFW-4.93 lv1 a:0x315A00-0x315A14]
/// [OFW-4.93 lv1 a:0x315C14-0x315C1C] return it too.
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

/// The doubleword at +192 and at +184 of a type 2 SPE after
/// `construct_logical_spe`.
///
/// The type 2 worker gives this value twice to 0x2FB284
/// [OFW-4.93 lv1 a:0x318750-0x318770], which stores both as it does for
/// [`LOGICAL_SPE_TYPE_0_STATE`].
pub const LOGICAL_SPE_TYPE_2_STATE: u64 = 0x0003_0000_0000_0000;

/// The size in bytes of the area that lv1 creates for a type 1 SPE
/// [OFW-4.93 lv1 a:0x2FED4C]: 512 KB.
///
/// # The regions
///
/// Both regions take their address from the region function
/// [OFW-4.93 lv1 a:0x2CEC78], with the partition's region context
/// [OFW-4.93 lv1 a:0x2FED24-0x2FED48] [OFW-4.93 lv1 a:0x2FF540-0x2FF56C].
/// `allocate_memory` uses the same function and context
/// [OFW-4.93 lv1 a:0x2DEA68-0x2DEA94]. The function takes the size
/// exponent of the region [OFW-4.93 lv1 a:0x2CED34-0x2CED48]. It
/// increments the context's counter [OFW-4.93 lv1 a:0x2CED84-0x2CED94],
/// and encodes the old value in the address
/// [OFW-4.93 lv1 a:0x2CED98-0x2CEDA8]. It repeats with the next value
/// while the partition holds a region at that address
/// [OFW-4.93 lv1 a:0x2CEDE4-0x2CEDEC]; see `lv1::memory`. So the area
/// takes a free value of the partition's region counter, and the shadow
/// page takes the next free value.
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
///
/// # The shadow page
///
/// lv1 backs the shadow page with a page of its own memory. The page
/// allocator fills the page with zeros [OFW-4.93 lv1 a:0x2FF5C4]
/// [OFW-4.93 lv1 a:0x2C14F8-0x2C1508]. The region keeps the page's real
/// address at +168 [OFW-4.93 lv1 a:0x2FF5D8]. The type 1 worker then
/// writes 0 to the fields of Linux `struct spe_shadow`
/// [OFW-4.93 lv1 a:0x315A1C-0x315A2C] [OFW-4.93 lv1 a:0x2FC250-0x2FC2EC].
/// So after the call each byte of the shadow page is 0.
///
/// `write_htab_entry` (hypercall 1) finds the region that holds an
/// entry's page in the partition's regions [OFW-4.93 lv1 a:0x2D2510]
/// [OFW-4.93 lv1 a:0x2D2614-0x2D262C]. It then asks the region's class
/// for the real address [OFW-4.93 lv1 a:0x2D3084-0x2D30C4]. The class of
/// the shadow page [OFW-4.93 lv1 a:0x2FF5B4-0x2FF5B8] translates at
/// [OFW-4.93 lv1 a:0x2FF754], with these steps in this order:
///
/// 1. It checks a byte of the region that the region constructor sets
///    to 0 [OFW-4.93 lv1 a:0x2FF384-0x2FF38C] [OFW-4.93 lv1 a:0x2CF4FC].
///    A live shadow page passes.
/// 2. A page larger than the shadow page fails; see
///    `WRITE_HTAB_SHADOW_PAGE_SIZE_R3`.
/// 3. An entry that is not read only fails; see
///    `WRITE_HTAB_SHADOW_WRITABLE_R3`.
/// 4. The real address is the backing page's address plus the page's
///    offset in the region [OFW-4.93 lv1 a:0x2FF7E4-0x2FF7F0].
///
/// The writer searches for a duplicate entry before it translates
/// [OFW-4.93 lv1 a:0x2D2F20-0x2D3038].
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
///
/// # The irq outlets
///
/// The type 1 worker gives the SPE one irq outlet for each interrupt
/// class from 0 to 2 [OFW-4.93 lv1 a:0x315A38-0x315AE8]:
///
/// - It allocates a 160-byte object and constructs it as an outlet
///   [OFW-4.93 lv1 a:0x315A84-0x315AAC].
/// - The outlet constructor [OFW-4.93 lv1 a:0x2FF934] calls the event
///   receive port constructor [OFW-4.93 lv1 a:0x2FF954]. So the outlet
///   takes the first free id of the partition's object table; see
///   `lv1::event_port`.
/// - It stores the outlets of classes 0, 1 and 2 at +120, +128 and +136
///   of the SPE [OFW-4.93 lv1 a:0x315AEC-0x315B10].
///
/// # Getting an irq outlet
///
/// The handler of `get_spe_irq_outlet` (hypercall 78)
/// [OFW-4.93 lv1 a:0x2FC968] gives r3, r4 and the address of a stack slot
/// to the worker [OFW-4.93 lv1 a:0x2FC9F0-0x2FC9FC]. It then copies the
/// slot to the return slot of r4 and returns the worker's r3
/// [OFW-4.93 lv1 a:0x2FCA00-0x2FCA14] [OFW-4.93 lv1 a:0x2FCA78]. It copies
/// the slot on each path, and a failing worker leaves the slot unwritten.
/// So r4 of a failed call is a stack value that no source gives. The
/// handler writes no return slot of r5 to r10, and the vector's entry
/// zeroes the slots [OFW-4.93 lv1 a:0x0C08]. So r5 to r10 return 0.
///
/// The worker [OFW-4.93 lv1 a:0x2FC738] does these steps in this order:
///
/// 1. A class above 2 returns `LV1_ILLEGAL_PARAMETER_VALUE` (-17), marked
///    with bit 1 of the high word for r4
///    [OFW-4.93 lv1 a:0x2FC738] [OFW-4.93 lv1 a:0x2FC764]
///    [OFW-4.93 lv1 a:0x2FC8F8-0x2FC908].
/// 2. It looks up r3 in the partition's object table, and checks that
///    the object's class word at +48 is the SPE class in the TOC slot at
///    r2 - 4704 [OFW-4.93 lv1 a:0x2FC768-0x2FC88C]. A failed check
///    returns `LV1_NO_ENTRY` (-6), marked with bit 0 for r3
///    [OFW-4.93 lv1 a:0x2FC890-0x2FC89C].
/// 3. It calls the method in the TOC slot at r2 - 4696 on the SPE
///    [OFW-4.93 lv1 a:0x2FC90C-0x2FC964]: the function descriptor
///    [OFW-4.93 lv1 a:0x34AAF0] of the method [OFW-4.93 lv1 a:0x2FA588].
///    The call function [OFW-4.93 lv1 a:0x2F999C] takes the SPE's lock at
///    +216 [OFW-4.93 lv1 a:0x2F99A4-0x2F9A94]. It calls the method when
///    bits 36 to 38 (mask 0x0000007000000000) of the doubleword at +184
///    are 0 [OFW-4.93 lv1 a:0x2F9A98-0x2F9AE8], and returns the method's
///    r3. The type 1 worker sets that doubleword to 0x0002000000000000
///    [OFW-4.93 lv1 a:0x315928-0x315948] [OFW-4.93 lv1 a:0x2FA6AC], so a
///    new SPE passes.
/// 4. The method stores the id at +72 of the class's outlet in the slot,
///    and returns 0 [OFW-4.93 lv1 a:0x2FA588-0x2FA5A0].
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
///
/// # Setting the transition notifier
///
/// The handler of `set_spe_transition_notifier` (hypercall 64)
/// [OFW-4.93 lv1 a:0x2FCF68] gives r3, r4 and r5 to the worker
/// [OFW-4.93 lv1 a:0x2FCFF8-0x2FD004]. It returns the worker's r3
/// [OFW-4.93 lv1 a:0x2FD070], and writes no return slot. The vector's
/// entry zeroes the slots [OFW-4.93 lv1 a:0x0C08]. So r4 to r10 return 0
/// on each path.
///
/// The worker [OFW-4.93 lv1 a:0x2FCA94] does these steps in this order:
///
/// 1. It looks up r3 in the partition's object table, and checks that
///    the object's class word at +48 is the SPE class in the TOC slot at
///    r2 - 4704 [OFW-4.93 lv1 a:0x2FCAC0-0x2FCBE0]. A failed check
///    returns `LV1_NO_ENTRY` (-6), marked with bit 0 for r3
///    [OFW-4.93 lv1 a:0x2FCBE4-0x2FCBF0].
/// 2. When r5 is 0, it calls the method with no port and a mask of 0
///    [OFW-4.93 lv1 a:0x2FCC58-0x2FCC5C] [OFW-4.93 lv1 a:0x2FCF38-0x2FCF64].
///    It does not read r4 on this path.
/// 3. It looks up r5 in the object table, and checks these fields of the
///    object [OFW-4.93 lv1 a:0x2FCC60-0x2FCE98]:
///
///    - the class word at +48 is the port class in the TOC slot at
///      r2 - 4688;
///    - the word at +136 is the word in the TOC slot at r2 - 4680;
///    - the byte at +148 is not 0.
///
///    A failed check returns `LV1_NO_ENTRY`, marked with bit 2 for r5
///    [OFW-4.93 lv1 a:0x2FCD78-0x2FCD88].
/// 4. It calls the method with the port and with r4 as the mask
///    [OFW-4.93 lv1 a:0x2FCE9C-0x2FCEC4], and returns the method's r3.
///
/// Both calls go through the call function of `get_spe_irq_outlet`, with
/// the method in the TOC slot at r2 - 4672. That slot holds the function
/// descriptor [OFW-4.93 lv1 a:0x34AAD8] of the method
/// [OFW-4.93 lv1 a:0x2FA4E8]. A new SPE of each type passes the
/// check of the call function on its doubleword at +184; see
/// [`logical_spe_constructed_flags`] and [`SPE_CALL_BUSY_BITS`].
///
/// # The objects that the notifier accepts
///
/// A port that `construct_event_receive_port` constructs passes each
/// check of step 3; see `lv1::event_port`:
///
/// - The port constructor gives the object constructor the class in the
///   TOC slot at r2 - 8032 [OFW-4.93 lv1 a:0x2DF61C]
///   [OFW-4.93 lv1 a:0x2CC6A8]. That slot and the slot at r2 - 4688
///   hold the same class [OFW-4.93 lv1 a:0x3580D8]
///   [OFW-4.93 lv1 a:0x358DE8].
/// - The port constructor stores its r6 at +136
///   [OFW-4.93 lv1 a:0x2DF664]. The function of hypercall 18 gives it the
///   word in the TOC slot at r2 - 7896 [OFW-4.93 lv1 a:0x2E2538]. That
///   slot and the slot at r2 - 4680 hold the same word
///   [OFW-4.93 lv1 a:0x358160] [OFW-4.93 lv1 a:0x358DF0].
/// - The byte at +148 is 1 when the object constructor succeeds.
///
/// An irq outlet fails step 3. Its constructor gives the port
/// constructor the word in the TOC slot at r2 - 4472
/// [OFW-4.93 lv1 a:0x2FF94C], which holds a different word
/// [OFW-4.93 lv1 a:0x358EC0].
///
/// An irq outlet passes each check of `connect_irq_plug_ext` that a port
/// passes; see `lv1::irq_plug`:
///
/// - The outlet constructor gives the port constructor its own r3 to r5
///   [OFW-4.93 lv1 a:0x2FF934-0x2FF954]. So the outlet's class word at
///   +48 is the port class, from the TOC slot at r2 - 8032.
/// - The handler compares the class word with the class in the TOC slot
///   at r2 - 7072 [OFW-4.93 lv1 a:0x2EA18C-0x2EA198]. lv1 runs with the
///   TOC 0x35A038; see `lv1::dispatch`. That slot and the slot at
///   r2 - 8032 hold the same class
///   [OFW-4.93 lv1 a:0x358498] [OFW-4.93 lv1 a:0x3580D8].
/// - The port constructor sets +148 to 1 when the object constructor
///   writes no status [OFW-4.93 lv1 a:0x2DF668-0x2DF694]. The type 1
///   worker gives it a status slot of 0, and continues only when the slot
///   is still 0
///   [OFW-4.93 lv1 a:0x315A7C-0x315A8C] [OFW-4.93 lv1 a:0x315ABC-0x315ACC].
/// - After the port constructor, the outlet constructor writes only +0
///   and +152 of the outlet [OFW-4.93 lv1 a:0x2FF958-0x2FF968]. The
///   function that it calls next links the outlet to the 152-byte object
///   through the list at +104 of the outlet
///   [OFW-4.93 lv1 a:0x2CB224] [OFW-4.93 lv1 a:0x2CB274-0x2CB2A4]. So the
///   connection at +128, the pending byte at +149 and the list at +96 keep
///   the values that the port constructor gave them.
/// - The type 1 worker puts each outlet, and then the SPE, in the
///   partition's object table [OFW-4.93 lv1 a:0x315C90-0x315CAC]. The
///   function stores an object in the slot that its id at +72 names
///   [OFW-4.93 lv1 a:0x2CB6B8-0x2CB758].
///
/// # The notifier method
///
/// The method [OFW-4.93 lv1 a:0x2FA4E8] does these steps in this order:
///
/// 1. A mask bit that is not set in the doubleword at +160 of the SPE
///    returns `LV1_ILLEGAL_PARAMETER_VALUE` (-17), marked with bit 1 for
///    r4 [OFW-4.93 lv1 a:0x2FA4FC-0x2FA52C].
/// 2. It adds a reference to the new port when the port is not 0, and
///    stores the port at +144 of the SPE. It then removes a reference
///    from the port that +144 held when that port is not 0
///    [OFW-4.93 lv1 a:0x2FA530-0x2FA548] [OFW-4.93 lv1 a:0x2FA570-0x2FA584].
///    The reference count is the word at +8 of the port
///    [OFW-4.93 lv1 a:0x2BED58-0x2BED6C] [OFW-4.93 lv1 a:0x2BEE78-0x2BEE8C].
/// 3. It stores the mask at +152 of the SPE, and returns 0
///    [OFW-4.93 lv1 a:0x2FA54C-0x2FA550].
///
/// The SPE constructor sets +144, +152 and +160 to 0
/// [OFW-4.93 lv1 a:0x2FA680-0x2FA688]. The type 1 worker then sets +160
/// to `LOGICAL_SPE_TYPE_1_TRANSITION_MASK`. A call with r5 = 0 passes
/// step 1 of the method with the mask 0. It then stores 0 at +144 and
/// +152, the values that the constructor set, and removes a reference
/// from the port of an earlier call [OFW-4.93 lv1 a:0x2FA530-0x2FA550].
/// So it clears the notifier of an earlier call.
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
///
/// # Setting the run timeout
///
/// The handler of `logical_spu_set_run_timeout` (hypercall 138)
/// [OFW-4.93 lv1 a:0x31BD54] gives r3 and r4 to the worker
/// [OFW-4.93 lv1 a:0x31BDDC-0x31BDE4]. It returns the worker's r3
/// [OFW-4.93 lv1 a:0x31BE50], and writes no return slot. The vector's
/// entry zeroes the slots [OFW-4.93 lv1 a:0x0C08]. So r4 to r10 return 0
/// on each path.
///
/// The worker [OFW-4.93 lv1 a:0x31BAF0] does these steps in this order:
///
/// 1. It calls the function [OFW-4.93 lv1 a:0x31D7D8] with the calling
///    partition and 1, and returns a nonzero status
///    [OFW-4.93 lv1 a:0x31BB10-0x31BB2C].
/// 2. It returns `LV1_CONDITION_NOT_SATISFIED` (-16), zero-extended, when
///    a flag of lv1's is 0
///    [OFW-4.93 lv1 a:0x31BB30-0x31BB40] [OFW-4.93 lv1 a:0x31BCC4-0x31BCD0].
/// 3. It looks up r3 in the partition's object table, and checks these
///    fields of the object [OFW-4.93 lv1 a:0x31BB44-0x31BD0C]:
///
///    - the class word at +48 is the SPE class in the TOC slot at
///      r2 - 128;
///    - the doubleword at +192 is 0x0002000000000000.
///
///    A failed check returns `LV1_NO_ENTRY` (-6), marked with bit 0 for r3
///    [OFW-4.93 lv1 a:0x31BC60-0x31BC6C].
/// 4. It gives r4 to the method in the TOC slot at r2 - 80, through the
///    call function [OFW-4.93 lv1 a:0x31A028], and returns the method's r3
///    [OFW-4.93 lv1 a:0x31BD18-0x31BD50]. That slot holds the function
///    descriptor [OFW-4.93 lv1 a:0x351348] of the method
///    [OFW-4.93 lv1 a:0x315688].
///
/// # The run timeout of a type 1 SPE
///
/// On the type 1 path, the worker of `construct_logical_spe`
/// [OFW-4.93 lv1 a:0x31A34C] makes the same call of
/// step 1 [OFW-4.93 lv1 a:0x31A678-0x31A680], and tests the same flag
/// as step 2 [OFW-4.93 lv1 a:0x31A6C0-0x31A6D0]. A type 1 SPE passes the
/// checks of step 3:
///
/// - The SPE constructor gives the object constructor the class in the
///   TOC slot at r2 - 5008 [OFW-4.93 lv1 a:0x2FA634]
///   [OFW-4.93 lv1 a:0x2FA650]. The object constructor stores it at +48
///   [OFW-4.93 lv1 a:0x2CC6A8]. The slots at r2 - 5008 and r2 - 128
///   hold the same class [OFW-4.93 lv1 a:0x358CA8]
///   [OFW-4.93 lv1 a:0x359FB8]. The descriptors of this handler and of
///   the `get_spe_irq_outlet` method beside the constructor give the same
///   TOC, 0x35A038 [OFW-4.93 lv1 a:0x351C6C] [OFW-4.93 lv1 a:0x34AAFC].
/// - The type 1 worker gives the SPE constructor 0x0002000000000000 in r7
///   and r8 [OFW-4.93 lv1 a:0x315928-0x315948]. The constructor stores r8
///   at +184 and r7 at +192
///   [OFW-4.93 lv1 a:0x2FA638] [OFW-4.93 lv1 a:0x2FA64C]
///   [OFW-4.93 lv1 a:0x2FA6AC-0x2FA6B4].
///
/// The call function takes the SPE's lock at +216
/// [OFW-4.93 lv1 a:0x31A030-0x31A118]. It then reads the doubleword at
/// +184:
///
/// - Bits 0x0000007000000000 are 0: it calls the method, and returns the
///   method's r3 [OFW-4.93 lv1 a:0x31A11C-0x31A18C].
/// - Bit 0x0000001000000000 is set: it returns `LV1_NO_ENTRY` (-6),
///   marked with bit 0 for r3
///   [OFW-4.93 lv1 a:0x31A1F0-0x31A200] [OFW-4.93 lv1 a:0x31A338-0x31A344].
/// - Otherwise it waits until bit 0x0000002000000000 is clear, and reads
///   +184 again [OFW-4.93 lv1 a:0x31A240-0x31A334].
///
/// The method [OFW-4.93 lv1 a:0x315688] does these steps in this order:
///
/// 1. A doubleword at +184 that is not 0x0002000000000000 returns
///    `LV1_WRONG_STATE` (-11), marked with bit 0 for r3
///    [OFW-4.93 lv1 a:0x315688-0x3156AC].
/// 2. It stores r4 at +584 of the SPE, and returns 0
///    [OFW-4.93 lv1 a:0x3156B0-0x3156B8].
///
/// The type 1 worker sets +584 to 0
/// [OFW-4.93 lv1 a:0x315908] [OFW-4.93 lv1 a:0x315958]. The start step
/// of the SPE reads +584 [OFW-4.93 lv1 a:0x3165B8-0x3165C0]. When it is
/// not 0, the step adds it to the time base, and arms a timer for that
/// deadline [OFW-4.93 lv1 a:0x3165C4-0x316604]. So r4 is the SPE's run
/// time limit in time base ticks, and 0 is no limit.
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
///
/// # Setting an interrupt mask
///
/// The handler of `set_spe_interrupt_mask` (hypercall 61)
/// [OFW-4.93 lv1 a:0x2FE570] gives r3, r4 and r5 to the worker
/// [OFW-4.93 lv1 a:0x2FE600-0x2FE60C]. It returns the worker's r3
/// [OFW-4.93 lv1 a:0x2FE614] [OFW-4.93 lv1 a:0x2FE678], and writes no
/// return slot. The vector's entry zeroes the slots
/// [OFW-4.93 lv1 a:0x0C08]. So r4 to r10 return 0 on each path.
///
/// The worker [OFW-4.93 lv1 a:0x2FE340] does these steps in this order:
///
/// 1. A class above 2 returns `SET_SPE_INTERRUPT_MASK_CLASS_R3`. The
///    worker does not read r3 or r5 on this path.
/// 2. It looks up r3 in the partition's object table, and checks that
///    the object's class word at +48 is the SPE class in the TOC slot at
///    r2 - 4704 [OFW-4.93 lv1 a:0x2FE370-0x2FE494]. A failed check
///    returns `LV1_NO_ENTRY` (-6), marked with bit 0 for r3
///    [OFW-4.93 lv1 a:0x2FE498-0x2FE4A4].
/// 3. It gives r4 and r5 to the method in the TOC slot at r2 - 4616,
///    through the call function of `get_spe_irq_outlet`, and returns the
///    method's r3 [OFW-4.93 lv1 a:0x2FE530-0x2FE56C]. That slot holds the
///    function descriptor [OFW-4.93 lv1 a:0x34AA78] of the method
///    [OFW-4.93 lv1 a:0x2FA23C]. The call function gives the method the
///    SPE, r4 and r5 [OFW-4.93 lv1 a:0x2F9AAC-0x2F9AE8]. A new SPE passes
///    its check on the doubleword at +184.
///
/// The method [OFW-4.93 lv1 a:0x2FA23C] does these steps in this order:
///
/// 1. It takes the outlet of the class from +120 + 8 * class of the SPE
///    [OFW-4.93 lv1 a:0x2FA23C-0x2FA254].
/// 2. It ANDs r5 with the entry of the class in
///    `SPE_INTERRUPT_CLASS_MASKS` [OFW-4.93 lv1 a:0x2FA24C-0x2FA25C].
/// 3. It gives the result to the method at +48 of the class of the
///    outlet's interrupt object at +152 [OFW-4.93 lv1 a:0x2FA260-0x2FA27C].
/// 4. A nonzero return gives `LV1_WRONG_STATE` (-11), marked with bit 0
///    for r3. Otherwise it returns 0 [OFW-4.93 lv1 a:0x2FA280-0x2FA2AC].
///
/// # The interrupt object of an outlet
///
/// The type 1 worker makes a 152-byte interrupt object before each outlet
/// [OFW-4.93 lv1 a:0x315A40-0x315A70]. It gives the object to the outlet
/// constructor [OFW-4.93 lv1 a:0x315AA4-0x315AAC], which stores it at
/// +152 of the outlet [OFW-4.93 lv1 a:0x2FF968]. The object's constructor
/// [OFW-4.93 lv1 a:0x3192C0] does these steps:
///
/// - Its base constructor [OFW-4.93 lv1 a:0x2FC370] stores the address of
///   the SPE's record at +224 at +88, the class at +96 and 0 at +112
///   [OFW-4.93 lv1 a:0x2FC3A8-0x2FC3B8]. The type 1 worker keeps that
///   address at +112 of the SPE [OFW-4.93 lv1 a:0x315A18]
///   [OFW-4.93 lv1 a:0x315A34], and gives it as r4
///   [OFW-4.93 lv1 a:0x315A5C].
/// - It stores the class in the TOC slot at r2 - 344 at +0
///   [OFW-4.93 lv1 a:0x3192F0-0x3192F8]. That slot holds the class
///   [OFW-4.93 lv1 a:0x359EE0]. The class's entry at +48
///   [OFW-4.93 lv1 a:0x363D28] holds the function descriptor
///   [OFW-4.93 lv1 a:0x3519D8] of the mask method
///   [OFW-4.93 lv1 a:0x3198F4].
///
/// The mask method takes the lock at +48 of the object
/// [OFW-4.93 lv1 a:0x3198FC-0x319948]. It then reads the doubleword at +0
/// of the SPE's record at +224 [OFW-4.93 lv1 a:0x31994C-0x319958]:
///
/// - 0: it stores the mask at +112 of the object, and returns 0
///   [OFW-4.93 lv1 a:0x3199F4-0x3199F8].
/// - Not 0: the doubleword is a physical SPU's record. A check of that
///   record that fails returns 1 [OFW-4.93 lv1 a:0x31995C-0x319974].
///   Otherwise the method stores the mask at +112 of the object and at
///   +0x100 + 8 * class of the address at +16 of the record, and returns
///   0 [OFW-4.93 lv1 a:0x319978-0x319990]. +0x100 + 8 * class is the
///   offset of the class's interrupt mask register in an SPE's privilege
///   1 area: 0x100, 0x108 and 0x110 for classes 0 to 2
///   [CBEA p:270] [CBEA p:271] [CBEA p:272].
///
/// The type 1 worker gives the SPE's record at +224 to the function
/// [OFW-4.93 lv1 a:0x2FC250] [OFW-4.93 lv1 a:0x315A18-0x315A2C], through
/// the branch at [OFW-4.93 lv1 a:0x319BD8] that its call targets, which
/// stores 0 at +0 of the record [OFW-4.93 lv1 a:0x2FC284]. So a new SPE
/// takes the first path, and the mask of each class starts at 0.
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

/// Bits 25 to 27 of the doubleword at +184 of an SPE. lv1's call function
/// calls an SPE method only when these bits are 0
/// [OFW-4.93 lv1 a:0x2F9A98-0x2F9AE8].
///
/// [PPC-Book1 p:2] The architecture numbers a register's bits from 0 at the most significant end, so bit 25 here is 1 << 38.
pub const SPE_CALL_BUSY_BITS: u64 = 0x0000_0070_0000_0000;

/// The doubleword at +184 of a new SPE of the type `spe_type` at the
/// firmware version `firmware`, or `None` when no read gives it.
///
/// The values come from the 4.93 worker of each type:
/// - type 0: [`LOGICAL_SPE_TYPE_0_STATE`];
/// - type 1: [`LOGICAL_SPE_TYPE_1_FLAGS`];
/// - type 2: [`LOGICAL_SPE_TYPE_2_STATE`].
///
/// No read gives the value at another firmware.
pub fn logical_spe_constructed_flags(firmware: &str, spe_type: u64) -> Option<u64> {
    match (firmware, spe_type) {
        ("4.93", LOGICAL_SPE_TYPE_0) => Some(LOGICAL_SPE_TYPE_0_STATE),
        ("4.93", LOGICAL_SPE_TYPE_1) => Some(LOGICAL_SPE_TYPE_1_FLAGS),
        ("4.93", LOGICAL_SPE_TYPE_2) => Some(LOGICAL_SPE_TYPE_2_STATE),
        _ => None,
    }
}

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
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the kernel addresses.
pub const LOGICAL_SPE_OBJECT_CAPTURE: &str = "lv2_logical_spe_object";

/// The console capture of the 4.93 kernel's type 0 logical SPE objects.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the kernel addresses.
pub const LOGICAL_SPE_TYPE_0_CAPTURE: &str = "lv2_logical_spe_type_0_objects";

/// The `sc` address of the 4.93 kernel's type 0 construct
/// [OFW-4.93 lv2_kernel a:0x80000000000356dc].
const TYPE_0_SC: u64 = 0x8000_0000_0003_56dc;

/// The 4.93 kernel's type 0 call that got the spe id `id`, whose outlets
/// took the next three ids.
///
/// The type 0 worker constructs the SPE object, which takes its id
/// [OFW-4.93 lv1 a:0x2FB7D8]. Its loop then makes one outlet per class
/// in class order: it allocates a 160-byte object and constructs it with
/// the outlet constructor [OFW-4.93 lv1 a:0x2FB8E8-0x2FB90C], as the
/// type 1 worker does; see [`SPE_IRQ_OUTLET_HANDLERS`].
const fn type_0_call(id: u64) -> GameOsSpeCall {
    GameOsSpeCall {
        sc: TYPE_0_SC,
        spe_type: LOGICAL_SPE_TYPE_0,
        id,
        outlets: [id + 1, id + 2, id + 3],
    }
}

/// The spe id and the outlet ids of each `construct_logical_spe` call of
/// the GameOS kernel's boot, for each firmware that a source gives the
/// ids for, in the boot's order.
///
/// The partition's other objects decide each id, so no image read gives
/// it. Two captures give the 4.93 ids:
/// - [`LOGICAL_SPE_OBJECT_CAPTURE`] reads the ids of the boot's type 1
///   call [OFW-4.93 lv2_kernel a:0x800000000004f188]. The kernel keeps the
///   outlet ids that `get_spe_irq_outlet` returns for classes 0 to 2
///   [OFW-4.93 lv2_kernel a:0x800000000004f1e4-0x800000000004f210].
/// - [`LOGICAL_SPE_TYPE_0_CAPTURE`] reads the spe ids of the boot's six
///   type 0 calls, which one `sc` makes in a loop
///   [OFW-4.93 lv2_kernel a:0x8000000000038794-0x80000000000387c8], and
///   the outlet ids that `get_spe_irq_outlet` returns for each SPE
///   [OFW-4.93 lv2_kernel a:0x8000000000035770-0x800000000003579c]. Each
///   call took four ids: the SPE's and its three outlets'. See
///   `type_0_call`.
pub const GAME_OS_SPE_CALLS: &[GameOsSpeCalls] = &[GameOsSpeCalls {
    firmware: "4.93",
    calls: &[
        GameOsSpeCall {
            sc: 0x8000_0000_0004_f188,
            spe_type: LOGICAL_SPE_TYPE_1,
            id: 11,
            outlets: [13, 14, 15],
        },
        type_0_call(32),
        type_0_call(36),
        type_0_call(40),
        type_0_call(44),
        type_0_call(48),
        type_0_call(52),
    ],
}];

/// The first of the kernel's calls at the `sc` address `sc` at the
/// firmware version `firmware`, or `None` when no source gives its spe id.
pub fn game_os_spe_call(firmware: &str, sc: u64) -> Option<&'static GameOsSpeCall> {
    game_os_spe_calls_at(firmware, sc).next()
}

/// Each of the kernel's calls at the `sc` address `sc` at the firmware
/// version `firmware`, in the boot's order.
pub fn game_os_spe_calls_at(
    firmware: &str,
    sc: u64,
) -> impl Iterator<Item = &'static GameOsSpeCall> + '_ {
    calls_of(GAME_OS_SPE_CALLS, firmware).filter(move |call| call.sc == sc)
}

/// The kernel's call that got the spe id `id` at the firmware version
/// `firmware`, or `None` when no source gives that id.
pub fn game_os_spe_by_id(firmware: &str, id: u64) -> Option<&'static GameOsSpeCall> {
    by_id_in(GAME_OS_SPE_CALLS, firmware, id)
}

/// The call of `table` at `firmware` that got the spe id `id`, from every
/// row of that firmware.
fn by_id_in<'a>(table: &'a [GameOsSpeCalls], firmware: &str, id: u64) -> Option<&'a GameOsSpeCall> {
    calls_of(table, firmware).find(|call| call.id == id)
}

/// Each call of every row of `table` at `firmware`, in table order.
fn calls_of<'a, 'f>(
    table: &'a [GameOsSpeCalls],
    firmware: &'f str,
) -> impl Iterator<Item = &'a GameOsSpeCall> + use<'a, 'f> {
    table
        .iter()
        .filter(move |calls| calls.firmware == firmware)
        .flat_map(|calls| calls.calls)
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

#[cfg(test)]
#[path = "tests/spe_type_0_console_tests.rs"]
mod type_0_console_tests;
