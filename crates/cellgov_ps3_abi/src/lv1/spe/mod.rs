//! The logical SPE of a partition, and the hypercalls on it.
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
//! The facts come from the 4.93 `lv1.self` and `lv2_kernel.self`, read
//! with `cellgov dev disasm`, and from console captures. In the item
//! docs, `+N` is the byte offset N in an object. An r3 "with rN marked"
//! has the bit of argument register rN in its high word: bit 32 for r3,
//! bit 33 for r4, and so on up to bit 38 for r9.
//!
//! Facts: `topic:lv1.spe`.

pub mod area;
pub mod authenticate;
pub mod disable_execution;
pub mod fault_copy;
pub mod interrupt_status;
pub mod mfc_control;
pub mod segment_request;
pub mod slb;
pub mod tlb;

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
/// The worker makes these checks in this order. The first failure is
/// the answer:
/// 1. A page shift in r3 to r7 outside 12 to 61 gets
///    `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with its register marked.
/// 2. A page shift above 48 gets `LV1_RESOURCE_SHORTAGE` (-2),
///    zero-extended.
/// 3. An r8 that names no virtual address space gets `LV1_NO_ENTRY`
///    (-6), with r8 marked.
/// 4. An SPE type in r9 other than 0, 1 and 2 gets
///    `LV1_ILLEGAL_PARAMETER_VALUE`, with r9 marked.
/// 5. For type 1 and type 2, a nonzero status of lv1's check function
///    is the answer. Type 1 also gets `LV1_CONDITION_NOT_SATISFIED`
///    (-16), zero-extended, when a flag of lv1's is 0.
///
/// When checks 1 to 3 pass, r7 of the answer is 0. The other values of
/// r4 to r9 in a failed call are stack values that no source gives. r10
/// returns 0.
///
/// Facts: `topic:lv1.spe.handler_of_construct_logical_spe`,
/// `topic:lv1.spe.worker_of_construct_logical_spe`.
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

/// The SPE type of the type 1 worker [OFW-4.93 lv1 a:0x31588C].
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
/// The 4.93 handler branches by r9 to the worker of type 0
/// [OFW-4.93 lv1 a:0x31A7EC], type 1 [OFW-4.93 lv1 a:0x31A72C] and type 2
/// [OFW-4.93 lv1 a:0x31A790].
///
/// Each worker gives the new SPE the first free id of the partition's
/// object table, as lv1 gives a port its id (see [`super::event_port`]).
/// Each worker then gives each of the SPE's three irq outlets an id; see
/// [`SPE_IRQ_OUTLET_HANDLERS`].
///
/// A type 0 call that succeeds returns these values, and the type 2
/// worker writes the same values:
/// - r4: the area + 0x60000;
/// - r5: the area + 0x40000;
/// - r6: the area;
/// - r7: 0;
/// - r8: the second area;
/// - r9: the id.
///
/// The area takes a value of the partition's region counter, and the
/// second area takes the next value, as the type 1 regions do. The
/// failure paths of the type 0 and type 2 workers return 0xFFFFFFFE.
///
/// A type 1 call that succeeds returns these values:
/// - r4: the area's address plus [`LOGICAL_SPE_PRIV2_OFFSET`];
/// - r5: the area's address plus [`LOGICAL_SPE_PROBLEM_OFFSET`];
/// - r6: the area's address, which is the local store;
/// - r8: the shadow page's address;
/// - r9: the SPE's id.
///
/// The type 1 worker fails with these statuses, zero-extended:
/// - `LV1_DENIED_BY_POLICY` (-4) when a flag of lv1's is 0;
/// - `LV1_RESOURCE_SHORTAGE` (-2) for a failed allocation, a nonzero
///   status of the SPE constructor, or a region that lv1 cannot create.
///
/// Facts: `topic:lv1.spe.id_of_a_new_spe`, `topic:lv1.spe.type_0_and_type_2_workers`,
/// `topic:lv1.spe.type_1_worker`, `topic:lv1.spe.type_2_worker`.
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
/// The type 0 worker gives this value twice to the function that
/// constructs the SPE [OFW-4.93 lv1 a:0x2FB7B8-0x2FB7D8].
///
/// Facts: `hcall:destruct_logical_spe`, `topic:lv1.spe.state_words_of_a_new_spe`.
pub const LOGICAL_SPE_TYPE_0_STATE: u64 = 0x0001_0000_0000_0000;

/// The doubleword at +192 and at +184 of a type 2 SPE after
/// `construct_logical_spe`.
///
/// The type 2 worker gives this value twice to the function that
/// constructs the SPE [OFW-4.93 lv1 a:0x318750-0x318770], as for
/// [`LOGICAL_SPE_TYPE_0_STATE`].
pub const LOGICAL_SPE_TYPE_2_STATE: u64 = 0x0003_0000_0000_0000;

/// The size in bytes of the area that lv1 creates for a type 1 SPE
/// [OFW-4.93 lv1 a:0x2FED4C]: 512 KB.
///
/// The area takes a free value of the partition's region counter, and
/// the shadow page takes the next free value, as for `allocate_memory`.
///
/// Facts: `topic:lv1.spe.regions_of_a_type_1_spe`.
pub const LOGICAL_SPE_AREA_SIZE: u64 = 0x8_0000;

/// The offset in the area of the problem state area
/// [OFW-4.93 lv1 a:0x315CC4].
pub const LOGICAL_SPE_PROBLEM_OFFSET: u64 = 0x4_0000;

/// The offset in the area of the priv2 area [OFW-4.93 lv1 a:0x315CD0].
pub const LOGICAL_SPE_PRIV2_OFFSET: u64 = 0x6_0000;

/// The r3 of `write_htab_entry` for a valid entry whose page lies in a
/// shadow page and is larger than it: `LV1_ACCESS_VIOLATION` (-5), with
/// r6 marked [OFW-4.93 lv1 a:0x2ED5C4-0x2ED5DC]
/// [OFW-4.93 lv1 a:0x2ED60C-0x2ED618].
///
/// The writer searches for a duplicate entry before the translation
/// checks the page size.
///
/// Facts: `topic:lv1.spe.shadow_page`, `topic:lv1.spe.translation_of_a_shadow_page`.
pub const WRITE_HTAB_SHADOW_PAGE_SIZE_R3: u64 = 0x0000_0008_FFFF_FFFB;

/// The r3 of `write_htab_entry` for a valid entry whose page lies in a
/// shadow page and that is not read only:
/// `LV1_ACCESS_VIOLATION` (-5), zero-extended
/// [OFW-4.93 lv1 a:0x2ED5E0-0x2ED604].
///
/// See [`super::page_table::read_only`] for the flag.
///
/// Facts: `topic:lv1.spe.translation_of_a_shadow_page`.
pub const WRITE_HTAB_SHADOW_WRITABLE_R3: u64 = zero_extended(LV1_ACCESS_VIOLATION);

/// The r3 of `write_htab_entry` for a valid entry whose page lies in the
/// area or the shadow page of a destroyed type 0 or type 1 SPE:
/// `LV1_ACCESS_VIOLATION` (-5), zero-extended
/// [OFW-4.93 lv1 a:0x2ED55C-0x2ED574] [OFW-4.93 lv1 a:0x2ED5FC-0x2ED604].
///
/// The region lookup runs before the duplicate search, and before the
/// translation checks the page's size and the read only flag. So this r3
/// holds for a duplicate entry and for each flag. It also holds for each
/// page size that passes the large page checks, which run before the
/// lookup.
///
/// Facts: `topic:lv1.spe.a_dead_spe_region`, `topic:lv1.spe.type_0_teardown`,
/// `topic:lv1.memory.region_teardown`,
/// `topic:lv1.memory.region_lookup_of_write_htab_entry`.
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
/// The type 1 worker gives the SPE one irq outlet for each interrupt
/// class, at +120, +128 and +136 of the SPE. Each outlet takes the first
/// free id of the partition's object table, as a port does; see
/// [`super::event_port`]. An irq outlet passes each check of
/// `connect_irq_plug_ext` that a port passes. Its connection at +128,
/// its pending byte at +149 and its list at +96 keep the values that the
/// port constructor gave them.
///
/// The worker makes these checks in this order. The first failure is
/// the answer:
/// 1. A class in r4 above 2 gets `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
///    with r4 marked.
/// 2. An r3 that names no SPE gets `LV1_NO_ENTRY` (-6), with r3 marked.
///
/// A new SPE passes the check of the call function on its doubleword at
/// +184. A call that passes returns the id of the class's outlet in r4.
/// r4 of a failed call is a stack value that no source gives. r5 to r10
/// return 0.
///
/// Facts: `hcall:get_spe_irq_outlet`, `topic:lv1.spe.irq_outlets_of_a_type_1_spe`,
/// `topic:lv1.spe.an_irq_outlet_in_connect_irq_plug_ext`,
/// `topic:lv1.spe.worker_of_get_spe_irq_outlet`.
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
/// The worker makes these checks in this order. The first failure is
/// the answer:
/// 1. An r3 that names no SPE gets
///    [`SET_SPE_TRANSITION_NOTIFIER_SPE_NO_ENTRY_R3`].
/// 2. A nonzero r5 that names no event receive port gets
///    [`SET_SPE_TRANSITION_NOTIFIER_PORT_NO_ENTRY_R3`]. A port that
///    `construct_event_receive_port` constructs passes, and an irq outlet
///    fails.
/// 3. A mask bit in r4 that the SPE does not accept gets
///    [`SET_SPE_TRANSITION_NOTIFIER_MASK_R3`];
///    [`logical_spe_transition_mask`] gives the bits that it accepts.
///
/// A call that passes stores the port at +144 and the mask at +152 of
/// the SPE. It adds a reference to the new port and removes one from the
/// old port. A call with r5 = 0 does not read r4, and clears the
/// notifier of an earlier call. r4 to r10 of the answer are 0 on each
/// path.
///
/// The worker calls the method through the call function of
/// `get_spe_irq_outlet`. A new SPE of each type passes the check of the
/// call function on its doubleword at +184; see
/// [`logical_spe_constructed_flags`] and [`SPE_CALL_BUSY_BITS`].
///
/// Facts: `hcall:set_spe_transition_notifier`,
/// `topic:lv1.spe.worker_of_set_spe_transition_notifier`,
/// `topic:lv1.spe.objects_that_the_transition_notifier_accepts`,
/// `topic:lv1.spe.transition_notifier_method`.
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
/// The worker makes these checks in this order. The first failure is
/// the answer:
/// 1. A nonzero status of lv1's check function is the answer.
/// 2. A flag of lv1's that is 0 gets `LV1_CONDITION_NOT_SATISFIED`
///    (-16), zero-extended.
/// 3. An r3 that names no SPE, or an SPE whose doubleword at +192 is not
///    [`LOGICAL_SPE_TYPE_1_STATE`], gets [`SPE_RUN_TIMEOUT_NO_ENTRY_R3`].
/// 4. The call function returns `LV1_NO_ENTRY` (-6), with r3 marked,
///    for an SPE that holds [`DESTRUCT_LOGICAL_SPE_BUSY_BIT`].
/// 5. The method returns `LV1_WRONG_STATE` (-11), with r3 marked, for
///    an SPE whose doubleword at +184 is not
///    [`LOGICAL_SPE_TYPE_1_FLAGS`].
///
/// A new type 1 SPE passes the checks of steps 3 to 5. Steps 1 and 2
/// repeat the call and the flag test of its construct. A call that passes
/// stores r4 at +584 of the SPE and returns 0. r4 is the SPE's run time
/// limit in time base ticks, and 0 is no limit. r4 to r10 of the answer
/// are 0 on each path.
///
/// Facts: `topic:lv1.spe.worker_of_logical_spu_set_run_timeout`,
/// `topic:lv1.spe.run_timeout_of_a_type_1_spe`.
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
/// other than a type 1 SPE: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x31BC60-0x31BC6C].
///
/// Such an object is of another class, or is an SPE whose doubleword at
/// +192 is not [`LOGICAL_SPE_TYPE_1_STATE`]
/// [OFW-4.93 lv1 a:0x31BCFC-0x31BD0C].
pub const SPE_RUN_TIMEOUT_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The handler of hypercall 207 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnableLogicalSpeHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `enable_logical_spe` handler.
    pub handler: u32,
    /// The number of physical SPUs, from index 0, that lv1 gave the
    /// kernel's type 0 SPEs on the console.
    pub spus: u64,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 207 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
///
/// The handler returns [`ENABLE_LOGICAL_SPE_NO_ENTRY_R3`] for an r3 that
/// names no SPE, and for an SPE whose doubleword at +192 is not
/// [`ENABLE_LOGICAL_SPE_STATE`]. Otherwise it calls the enable method, and
/// returns the method's r3. r4 to r10 of the answer are 0.
///
/// The enable method takes the index of a physical SPU in r4 of the call.
/// It makes these checks in this order. The first failure is the answer:
/// 1. An SPE that an earlier call enabled gets
///    [`ENABLE_LOGICAL_SPE_WRONG_STATE_R3`].
/// 2. An index past lv1's SPU count gets `LV1_NO_ENTRY` (-6), with r4
///    marked.
/// 3. An SPU that another SPE holds gets [`ENABLE_LOGICAL_SPE_BUSY_R3`].
/// 4. An SPU whose state word is 2 can get the r3 of check 2.
/// 5. An SPU that lv1 reserves for itself gets
///    [`ENABLE_LOGICAL_SPE_BUSY_R3`].
///
/// CellGov holds no state for checks 4 and 5. On the console, the
/// kernel's calls pass both.
///
/// A call that passes gives the SPU to the SPE and returns 0. The
/// doubleword at +184 of the SPE is then
/// [`LOGICAL_SPE_TYPE_0_ENABLED_FLAGS`], and the doubleword at
/// [`LOGICAL_SPE_STATUS_OFFSET`] of its shadow page is
/// [`LOGICAL_SPE_ENABLED_STATUS`]. The doublewords at
/// [`authenticate::SPE_START_ZEROED_COPY_OFFSETS`] of the page are 0. The
/// method sends events only to the SPE's transition notifier.
///
/// The 4.93 `spus` is 6. On the console, the kernel ran a group of six SPU
/// threads at once; see the capture `spu_dma_contention`.
///
/// Facts: `topic:lv1.spe.handler_of_enable_logical_spe`,
/// `topic:lv1.spe.enable_method_of_a_type_0_spe`.
pub const ENABLE_LOGICAL_SPE_HANDLERS: &[EnableLogicalSpeHandler] = &[EnableLogicalSpeHandler {
    firmware: "4.93",
    handler: 0x2FD394,
    spus: 6,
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
/// [OFW-4.93 lv1 a:0x315928-0x315948].
///
/// Facts: `hcall:destruct_logical_spe`, `topic:lv1.spe.state_words_of_a_new_spe`.
pub const LOGICAL_SPE_TYPE_1_STATE: u64 = 0x0002_0000_0000_0000;

/// The doubleword at +192 that `enable_logical_spe` requires of an SPE
/// [OFW-4.93 lv1 a:0x2FD63C-0x2FD64C].
pub const ENABLE_LOGICAL_SPE_STATE: u64 = 0x0001_0000_0000_0000;

/// The r3 of `enable_logical_spe` for a failed step of its handler:
/// `LV1_NO_ENTRY` (-6), marked with bit 0 for r3
/// [OFW-4.93 lv1 a:0x2FD548-0x2FD554].
pub const ENABLE_LOGICAL_SPE_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `enable_logical_spe` for an SPE that an earlier call enabled:
/// `LV1_WRONG_STATE` (-11), with r3 marked
/// [OFW-4.93 lv1 a:0x2FBE18-0x2FBE38].
pub const ENABLE_LOGICAL_SPE_WRONG_STATE_R3: u64 = 0x0000_0001_FFFF_FFF5;

/// The r3 of `enable_logical_spe` for the index of a physical SPU that
/// another SPE holds: `LV1_BUSY` (-9), with r4 marked
/// [OFW-4.93 lv1 a:0x2FBE94-0x2FBEA4].
pub const ENABLE_LOGICAL_SPE_BUSY_R3: u64 = 0x0000_0002_FFFF_FFF7;

/// The doubleword at +184 of a type 0 SPE after `enable_logical_spe`
/// [OFW-4.93 lv1 a:0x2FBC98-0x2FBCAC].
///
/// The value has [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`] and none of
/// [`SPE_CALL_BUSY_BITS`].
pub const LOGICAL_SPE_TYPE_0_ENABLED_FLAGS: u64 = 0x0001_0003_0000_0000;

/// The offset in an SPE's shadow page of its execution status doubleword
/// [OFW-4.93 lv1 a:0x2F97CC-0x2F97D8].
///
/// lv1 writes the doubleword with each new value of the SPE's doubleword
/// at +184. After `enable_logical_spe`, the 4.93 kernel reads it until it
/// is [`LOGICAL_SPE_ENABLED_STATUS`]
/// [OFW-4.93 lv2_kernel a:0x80000000000358e0-0x80000000000358ec].
///
/// Facts: `topic:lv1.spe.execution_status_of_an_spe`.
pub const LOGICAL_SPE_STATUS_OFFSET: u64 = 0xF00;

/// The execution status of an SPE that `enable_logical_spe` enabled
/// [OFW-4.93 lv1 a:0x2F97D0-0x2F97D8].
pub const LOGICAL_SPE_ENABLED_STATUS: u64 = 3;

/// The transition events that `enable_logical_spe` sends to the SPE's
/// transition notifier: 2 [OFW-4.93 lv1 a:0x2FBE74-0x2FBE78] and 4
/// [OFW-4.93 lv1 a:0x2FBD14-0x2FBD34].
///
/// lv1 sends an event only when the notifier's mask shares a bit with it
/// [OFW-4.93 lv1 a:0x2F9988-0x2F9998].
pub const ENABLE_LOGICAL_SPE_EVENTS: u64 = 0b110;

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
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
///
/// The handler returns [`DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3`] for an r3
/// that names no SPE, and for an SPE that holds
/// [`DESTRUCT_LOGICAL_SPE_BUSY_BIT`]. Otherwise the destroy method runs
/// and returns 0. The method releases the SPE's id and destroys the
/// SPE's three irq outlets. The type 0 and type 1 teardowns in it clear
/// the transition notifier, drop the port reference and destroy the
/// SPE's regions. The type 0 teardown also gives back the physical SPU of
/// an enabled SPE. r4 to r10 of the answer are 0.
///
/// Facts: `hcall:destruct_logical_spe`, `topic:lv1.spe.type_0_teardown`,
/// `topic:lv1.spe.type_1_teardown_s_regions`,
/// `topic:lv1.spe.handler_of_destruct_logical_spe`.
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

/// The mask bits that `set_spe_transition_notifier` accepts for a type 0
/// SPE: the type 0 worker sets the doubleword at +160 of the SPE to 7
/// [OFW-4.93 lv1 a:0x2FB844-0x2FB84C].
pub const LOGICAL_SPE_TYPE_0_TRANSITION_MASK: u64 = 0b111;

/// The mask bits that `set_spe_transition_notifier` accepts for a type 1
/// SPE: the type 1 worker sets the doubleword at +160 of the SPE to 7
/// [OFW-4.93 lv1 a:0x3159C4-0x3159CC].
pub const LOGICAL_SPE_TYPE_1_TRANSITION_MASK: u64 = 0b111;

/// The mask bits that `set_spe_transition_notifier` accepts for a type 2
/// SPE: the type 2 worker sets the doubleword at +160 of the SPE to 31
/// [OFW-4.93 lv1 a:0x3187DC-0x3187E4].
pub const LOGICAL_SPE_TYPE_2_TRANSITION_MASK: u64 = 0b1_1111;

/// The mask bits that `set_spe_transition_notifier` accepts for an SPE of
/// the type `spe_type` at the firmware version `firmware`, or `None` when
/// no read gives them.
pub fn logical_spe_transition_mask(firmware: &str, spe_type: u64) -> Option<u64> {
    match (firmware, spe_type) {
        ("4.93", LOGICAL_SPE_TYPE_0) => Some(LOGICAL_SPE_TYPE_0_TRANSITION_MASK),
        ("4.93", LOGICAL_SPE_TYPE_1) => Some(LOGICAL_SPE_TYPE_1_TRANSITION_MASK),
        ("4.93", LOGICAL_SPE_TYPE_2) => Some(LOGICAL_SPE_TYPE_2_TRANSITION_MASK),
        _ => None,
    }
}

/// The r3 of `set_spe_transition_notifier` for a mask with a bit that the
/// SPE does not accept: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r4
/// marked [OFW-4.93 lv1 a:0x2FA4FC-0x2FA52C].
pub const SET_SPE_TRANSITION_NOTIFIER_MASK_R3: u64 = 0x0000_0002_FFFF_FFEF;

/// The r3 of `set_spe_transition_notifier` for an r3 that names an object
/// of another class: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x2FCBE4-0x2FCBF0].
pub const SET_SPE_TRANSITION_NOTIFIER_SPE_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `set_spe_transition_notifier` for a nonzero r5 that names no
/// event receive port: `LV1_NO_ENTRY` (-6), with r5 marked
/// [OFW-4.93 lv1 a:0x2FCD78-0x2FCD88].
///
/// An irq outlet gets this r3. It has the class of a port, and a word at
/// +136 that differs from the port's word; see [`super::io_irq_outlet`].
///
/// Facts: `topic:lv1.spe.worker_of_set_spe_transition_notifier`,
/// `topic:lv1.spe.objects_that_the_transition_notifier_accepts`.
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
/// The worker makes these checks in this order. The first failure is
/// the answer:
/// 1. A class in r4 above 2 gets [`SET_SPE_INTERRUPT_MASK_CLASS_R3`].
///    The worker does not read r3 or r5 on this path.
/// 2. An r3 that names no SPE gets [`SET_SPE_INTERRUPT_MASK_NO_ENTRY_R3`].
/// 3. The method ANDs r5 with the class's entry of
///    [`SPE_INTERRUPT_CLASS_MASKS`], and gives the result to the
///    interrupt object of the class's irq outlet. A nonzero return of
///    the object gets `LV1_WRONG_STATE` (-11), with r3 marked.
///
/// The call function calls the method only when the doubleword at +184 of
/// the SPE has none of [`SPE_CALL_BUSY_BITS`]. The interrupt object of a
/// type 0 or type 1 SPE with no physical SPU keeps the mask and returns 0.
/// The mask of each class starts at 0. r4 to r10 of the answer are 0 on
/// each path.
///
/// For an enabled type 0 SPE, the interrupt object also stores the mask
/// in the class's interrupt mask register of the physical SPU, and
/// returns 0. `enable_logical_spe` stores the kept mask in the same
/// register.
///
/// Facts: `topic:lv1.spe.worker_of_set_spe_interrupt_mask`, `topic:lv1.spe.interrupt_mask_method`,
/// `topic:lv1.spe.interrupt_object_of_a_type_0_spe`,
/// `topic:lv1.spe.interrupt_object_of_an_irq_outlet`.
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
/// [OFW-4.93 lv1 a:0x358CA0]. The capture `lv1_spe_interrupt_mask_table`
/// reads the same table and slot in the reference console's lv1.
pub const SPE_INTERRUPT_CLASS_MASKS: [u64; SPE_IRQ_CLASSES] =
    [0xFFFF_FFFE_FFFF_FFF7, u64::MAX, u64::MAX];

/// The r3 of `set_spe_interrupt_mask` for a class above 2:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r4 marked
/// [OFW-4.93 lv1 a:0x2FE340] [OFW-4.93 lv1 a:0x2FE36C]
/// [OFW-4.93 lv1 a:0x2FE500-0x2FE510].
pub const SET_SPE_INTERRUPT_MASK_CLASS_R3: u64 = 0x0000_0002_FFFF_FFEF;

/// The r3 of `set_spe_interrupt_mask` for an r3 that names an object of
/// another class: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x2FE498-0x2FE4A4].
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
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
///
/// The worker makes these checks in this order. The first failure is
/// the answer:
/// 1. A class in r4 above 2 gets [`CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3`].
///    The worker does not read r3 on this path.
/// 2. An r3 that names no SPE gets
///    [`CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3`].
///
/// The worker then calls the clear method through the lock helper of
/// hypercall 54. The method returns 0 on each path. It acts only when
/// the doubleword at +184 of the SPE holds
/// [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`]. r4 to r10 of the answer
/// are 0.
///
/// For an enabled type 0 SPE, the method takes these steps:
/// 1. For class 1 with bit 0x2 of r5 set, it stores r6 AND
///    [`CLEAR_SPE_INTERRUPT_STATUS_CAUSE_MASK`] to `MFC_DSISR` in the shadow
///    page and in the physical SPU's privilege 1 area.
/// 2. It stores r5 AND the class's entry of [`SPE_INTERRUPT_CLASS_MASKS`]
///    to the class's interrupt status register of the physical SPU.
/// 3. It reads the register back, and copies the status and the fault
///    registers to the shadow page as hypercall 67 does.
///
/// For a type 1 SPE that holds the physical SPU, step 1 is the same. lv1
/// keeps the status of each class in an interrupt object. After step 1, the
/// method stores the bits of r5 that the kept status holds in the class's
/// interrupt status register, removes them from the kept status, and copies
/// what is left to the shadow page with the fault registers of step 3.
///
/// Facts: `hcall:clear_spe_interrupt_status`, `topic:lv1.spe.worker_of_clear_spe_interrupt_status`,
/// `lv1.spe.type_1_interrupts.clear_call`, `lv1.spe.type_1_interrupts.clear_copy_function`.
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

/// The bits of r6 that `clear_spe_interrupt_status` stores in `MFC_DSISR`
/// when it clears the data storage bit of class 1
/// [OFW-4.93 lv1 a:0x2FA32C-0x2FA334].
///
/// [CBEA p:220 s:15.5] The register defines only these bits: M, P, A, S and C.
///
/// Facts: `lv1.spe.clear_spe_interrupt_status_dsisr_order`.
pub const CLEAR_SPE_INTERRUPT_STATUS_CAUSE_MASK: u64 = 0x4E40_0000;

/// The bit of the doubleword at +184 of an SPE that the methods of two
/// calls test.
///
/// Without the bit:
/// - the method of `clear_spe_interrupt_status` changes nothing
///   [OFW-4.93 lv1 a:0x2FA2C0-0x2FA2D8];
/// - the method of `get_spe_interrupt_status` gives the status 0
///   [OFW-4.93 lv1 a:0x2FA46C-0x2FA48C] [OFW-4.93 lv1 a:0x2FA4E0-0x2FA4E4].
pub const CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT: u64 = 0x0000_0001_0000_0000;

/// The doubleword at +184 of a type 1 SPE after `construct_logical_spe`.
///
/// The type 1 worker gives the SPE constructor this value in r8
/// [OFW-4.93 lv1 a:0x315928-0x315948].
///
/// Facts: `hcall:destruct_logical_spe`.
pub const LOGICAL_SPE_TYPE_1_FLAGS: u64 = 0x0002_0000_0000_0000;

/// The doubleword at +184 of a type 1 SPE after its start method.
///
/// The start method stores this value [OFW-4.93 lv1 a:0x3157A4-0x3157B8]
/// after it puts the SPE on a run list of the SPE scheduler. Only the
/// worker of hypercall 99 calls the start method, and the method acts
/// only on an SPE that holds [`LOGICAL_SPE_TYPE_1_FLAGS`].
///
/// Facts: `hcall:clear_spe_interrupt_status`, `topic:lv1.spe.start_method_of_a_type_1_spe`.
pub const LOGICAL_SPE_TYPE_1_STARTED_FLAGS: u64 = 0x0002_0002_0000_0000;

/// The doubleword at +184 of a type 1 SPE that the SPE scheduler runs
/// [OFW-4.93 lv1 a:0x3164CC-0x3164E0].
///
/// The scheduler stores it only on an SPE from one of its two run lists,
/// and only the start method adds an SPE to those lists.
///
/// Facts: `hcall:clear_spe_interrupt_status`, `topic:lv1.spe.start_method_of_a_type_1_spe`.
pub const LOGICAL_SPE_TYPE_1_RUNNING_FLAGS: u64 = 0x0002_0003_0000_0000;

/// Bits 25 to 27 of the doubleword at +184 of an SPE. lv1's call function
/// calls an SPE method only when these bits are 0
/// [OFW-4.93 lv1 a:0x2F9A98-0x2F9AE8].
///
/// [PPC-Book1 p:2] The architecture numbers a register's bits from 0 at the most significant end, so bit 25 here is 1 << 38.
pub const SPE_CALL_BUSY_BITS: u64 = 0x0000_0070_0000_0000;

/// The doubleword at +184 of a new SPE of the type `spe_type` at the
/// firmware version `firmware`, or `None` when no read gives it.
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
/// Facts: `topic:lv1.spe.id_of_a_new_spe`, `topic:lv1.spe.type_0_and_type_2_workers`.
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
/// - [`LOGICAL_SPE_OBJECT_CAPTURE`] gives the ids of the boot's type 1
///   call.
/// - [`LOGICAL_SPE_TYPE_0_CAPTURE`] gives the ids of the boot's six
///   type 0 calls. Each call took four ids: the SPE's and its three
///   outlets'.
///
/// Facts: `hcall:construct_logical_spe`,
/// `topic:lv1.spe.4_93_kernel_s_calls_of_construct_logical_spe`.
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
#[path = "../tests/spe/spe_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/spe/spe_irq_outlet_tests.rs"]
mod irq_outlet_tests;

#[cfg(test)]
#[path = "../tests/spe/spe_transition_notifier_tests.rs"]
mod transition_notifier_tests;

#[cfg(test)]
#[path = "../tests/spe/spe_interrupt_mask_tests.rs"]
mod interrupt_mask_tests;

#[cfg(test)]
#[path = "../tests/spe/spe_enable_tests.rs"]
mod enable_tests;

#[cfg(test)]
#[path = "../tests/spe/spe_destruct_tests.rs"]
mod destruct_tests;

#[cfg(test)]
#[path = "../tests/spe/spe_clear_status_tests.rs"]
mod clear_status_tests;

#[cfg(test)]
#[path = "../tests/spe/spe_interrupt_mask_console_tests.rs"]
mod interrupt_mask_console_tests;

#[cfg(test)]
#[path = "../tests/spe/spe_construct_worker_tests.rs"]
mod construct_worker_tests;

#[cfg(test)]
#[path = "../tests/spe/spe_type_0_console_tests.rs"]
mod type_0_console_tests;
