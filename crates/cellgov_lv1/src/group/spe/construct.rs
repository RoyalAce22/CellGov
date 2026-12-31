//! Hypercall 57, `construct_logical_spe`, and the logical SPEs that the
//! hypervisor keeps for the partition.
//!
//! lv1 gives a new SPE an id in the partition's object table and two
//! regions: an area and a shadow page; see [`cellgov_ps3_abi::lv1::spe`].
//! Each SPE also gets three irq outlets, which the interrupt group keeps.
//!
//! The partition's other objects decide the spe id. Console captures give
//! the spe ids of the GameOS kernel's boot calls by their `sc` address, so
//! the handler reads [`HypercallRequest::pc`]. lv1 does not read it.

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::CONSTRUCT_LOGICAL_SPE;
use cellgov_ps3_abi::lv1::spe::{
    construct_logical_spe_handler, construct_logical_spe_worker, game_os_spe_by_id,
    game_os_spe_calls_at, GameOsSpeCall, LOGICAL_SPE_AREA_SIZE, LOGICAL_SPE_PRIV2_OFFSET,
    LOGICAL_SPE_PROBLEM_OFFSET, LOGICAL_SPE_TYPE_1, LOGICAL_SPE_TYPE_2,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::shadow::shadow_page_real;
use super::{SpeChange, LOGICAL_SPE_DESTROYED_SOURCE, LOGICAL_SPE_SOURCE};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::object_table::{CapturedIdRefusal, ObjectTable};
use crate::group::interrupt::InterruptChange;
use crate::group::memory::allocator::{CounterDraw, HeldRegions};
use crate::group::memory::{MemoryChange, MemoryGroupState};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: CONSTRUCT_LOGICAL_SPE,
    name: "construct_logical_spe",
    cost: None,
    handler: |request, input| {
        let table = ObjectTable {
            ports: input.groups.interrupt().ports(),
            spes: input.groups.spe().spes(),
            spaces: input.groups.memory().spaces(),
        };
        construct(
            request,
            input.firmware,
            input.groups.memory(),
            table,
            &HeldRegions::of(input.groups),
        )
    },
}];

/// The page shift that each of the 4.93 kernel's boot calls passes in
/// each of r3 to r7:
/// - the type 1 call [OFW-4.93 lv2_kernel a:0x800000000004f158-0x800000000004f168];
/// - the type 0 call [OFW-4.93 lv2_kernel a:0x80000000000356a8-0x80000000000356d0].
const KERNEL_PAGE_SHIFT: u64 = 12;

/// Log2 of the size of each shadow page: the page shift in r7 of the
/// kernel's calls, the only calls that the construct answers.
pub(super) const SHADOW_PAGE_SHIFT: u32 = KERNEL_PAGE_SHIFT as u32;

/// One logical SPE that the hypervisor constructed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogicalSpe {
    /// The spe id in the partition's object table, which the answer put
    /// in r9.
    pub id: u64,
    /// The SPE type, from r9 of the call.
    pub spe_type: u64,
    /// The vas id, from r8 of the call.
    pub vas_id: u64,
    /// The logical partition address of the SPE's area. The local store
    /// is at the start of the area, and the answer put this address in
    /// r6.
    pub area: u64,
    /// The logical partition address of the shadow page, which the answer
    /// put in r8.
    pub shadow: u64,
    /// The real address of the shadow page in CellGov's shadow page
    /// storage.
    pub shadow_real: u64,
}

/// Fields 1 to 6: the spe id, the SPE type, the vas id, the area's
/// address, the shadow page's address and its real address.
impl LaneValue for LogicalSpe {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.id);
        lanes.lane(2, 0, self.spe_type);
        lanes.lane(3, 0, self.vas_id);
        lanes.lane(4, 0, self.area);
        lanes.lane(5, 0, self.shadow);
        lanes.lane(6, 0, self.shadow_real);
    }
}

/// The partition's logical SPEs, by spe id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogicalSpeState {
    spes: BTreeMap<u64, LogicalSpe>,
    destroyed: BTreeMap<u64, LogicalSpe>,
}

impl LogicalSpeState {
    /// Each SPE, by its spe id.
    pub fn spes(&self) -> &BTreeMap<u64, LogicalSpe> {
        &self.spes
    }

    /// The SPE with the spe id `id`, or `None` when the hypervisor did not
    /// construct it.
    pub fn spe(&self, id: u64) -> Option<&LogicalSpe> {
        self.spes.get(&id)
    }

    /// Whether `id` is one of the irq outlets that the console gives the
    /// SPEs of the partition on the `firmware`'s boot path.
    pub(crate) fn owns_outlet(&self, firmware: &str, id: u64) -> bool {
        self.spes
            .values()
            .filter_map(|spe| game_os_spe_by_id(firmware, spe.id))
            .any(|call| call.outlets.contains(&id))
    }

    /// Keeps `spe`.
    pub(crate) fn construct(&mut self, spe: LogicalSpe) {
        self.spes.insert(spe.id, spe);
    }

    /// Each SPE that a destruct call destroyed, by its spe id, with the
    /// regions it held.
    pub fn destroyed(&self) -> &BTreeMap<u64, LogicalSpe> {
        &self.destroyed
    }

    /// Whether the hypervisor constructed a type 1 SPE, held or destroyed.
    pub(crate) fn type_1_constructed(&self) -> bool {
        self.spes
            .values()
            .chain(self.destroyed.values())
            .any(|spe| spe.spe_type == LOGICAL_SPE_TYPE_1)
    }

    /// The number of shadow pages of CellGov's storage that constructs
    /// gave: one per SPE, held or destroyed. It only goes up, so no two
    /// SPEs get the same page.
    pub(crate) fn pages_given(&self) -> u64 {
        (self.spes.len() + self.destroyed.len()) as u64
    }

    /// Removes the SPE with the spe id `id`, and keeps it as destroyed.
    pub(crate) fn destruct(&mut self, id: u64) {
        let spe = self.spes.remove(&id);
        debug_assert!(spe.is_some(), "a destruct of no SPE {id}");
        if let Some(spe) = spe {
            self.destroyed.insert(id, spe);
        }
    }

    /// The sync-state terms of the SPEs and the destroyed SPEs.
    ///
    /// Each SPE is one object of the lane source `LOGICAL_SPE_SOURCE`,
    /// and each destroyed SPE one object of
    /// `LOGICAL_SPE_DESTROYED_SOURCE`, keyed by its index in spe id order.
    /// A state with no SPE and no destroyed SPE adds no term.
    pub fn sync_term(&self) -> u128 {
        let term = |source: u8, spes: &BTreeMap<u64, LogicalSpe>| {
            (0u64..)
                .zip(spes.values())
                .fold(0u128, |sum, (index, spe)| {
                    sum.wrapping_add(lanes::value_term(source, index, spe))
                })
        };
        term(LOGICAL_SPE_SOURCE, &self.spes)
            .wrapping_add(term(LOGICAL_SPE_DESTROYED_SOURCE, &self.destroyed))
    }
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// The refusal text when the object ids of `call` are not lv1's answer to
/// it, or `None` when they are.
///
/// The spe id must be free, and each lower id must be held; see
/// [`ObjectTable::check_captured`]. Each outlet id must be free, and not
/// released.
///
/// The outlet ids get no lower-id check. On the console, another thread's
/// port can take an id between the spe id and the outlet ids. CellGov
/// answers the call before that port call, so that id is free here.
///
/// Facts: `hcall:construct_logical_spe`.
fn object_id_refusal(
    table: ObjectTable<'_>,
    firmware: &str,
    call: &GameOsSpeCall,
) -> Option<&'static str> {
    let held = "a logical SPE construct whose spe id the hypervisor already holds";
    match table.check_captured(firmware, call.id) {
        Ok(()) => {}
        Err(CapturedIdRefusal::NoHeldIdSource) => {
            return Some(
                "a logical SPE construct at a firmware whose held object ids no source gives",
            )
        }
        Err(CapturedIdRefusal::Held) => return Some(held),
        Err(CapturedIdRefusal::LowerFree) => return Some(
            "a logical SPE construct while a lower object id is free, so lv1 would give it that id",
        ),
        Err(CapturedIdRefusal::Released) => return Some(
            "a logical SPE construct at or above a released object id, which lv1 frees at an unknown time",
        ),
    }
    if call.outlets.iter().any(|&outlet| table.holds(outlet)) {
        return Some("a logical SPE construct whose outlet id the hypervisor already holds");
    }
    if call
        .outlets
        .iter()
        .any(|&outlet| table.ports.is_released(outlet))
    {
        return Some(
            "a logical SPE construct whose outlet id is released, which lv1 frees at an unknown time",
        );
    }
    None
}

/// The kernel's call at the `sc` address `sc` that the construct answers
/// next, or `None` when no source gives a spe id for that address.
///
/// The 4.93 kernel's type 0 calls share one `sc`; see
/// [`game_os_spe_calls_at`]. The answer is the first of them whose spe
/// id the hypervisor neither holds nor destroyed. When each id is held or
/// destroyed, the id checks of one of the calls refuse the construct:
/// - the first destroyed call, whose released id gives the released
///   refusal;
/// - else the last call, whose held id gives the held refusal.
fn next_call(firmware: &str, sc: u64, spes: &LogicalSpeState) -> Option<&'static GameOsSpeCall> {
    let destroyed = |call: &&GameOsSpeCall| spes.destroyed().contains_key(&call.id);
    let constructed = |call: &&GameOsSpeCall| spes.spe(call.id).is_some() || destroyed(call);
    game_os_spe_calls_at(firmware, sc)
        .find(|call| !constructed(call))
        .or_else(|| game_os_spe_calls_at(firmware, sc).find(destroyed))
        .or_else(|| game_os_spe_calls_at(firmware, sc).last())
}

/// The refusal text for a call whose spe id no source gives, by the SPE
/// type `spe_type` in r9.
///
/// The text names what CellGov does not know:
/// - type 2: the first free object id at the call. The call follows a
///   destruct, and lv1 frees the destroyed SPE's id at an unknown time;
/// - type 0 or 1: the spe id at the call's address;
/// - a type with no worker: r4 to r6, r8 and r9 of lv1's error, which are
///   stack values.
///
/// Facts: `topic:lv1.spe.id_reuse_after_a_destruct`,
/// `topic:lv1.spe.worker_of_construct_logical_spe`.
fn uncaptured_call(firmware: &str, spe_type: u64) -> &'static str {
    match construct_logical_spe_worker(firmware, spe_type).map(|worker| worker.spe_type) {
        Some(LOGICAL_SPE_TYPE_2) => {
            "a type 2 logical SPE construct, whose first free object id no source gives"
        }
        Some(_) => "a logical SPE construct whose spe id no source gives for its address",
        None => {
            "a logical SPE construct of a type with no lv1 worker, whose r4 to r6, r8 and r9 no source gives"
        }
    }
}

/// Whether the call passes the inputs of the kernel's call: the kernel's
/// page shift in r3 to r7, and the SPE type `spe_type` in r9.
fn kernel_inputs(request: &HypercallRequest, spe_type: u64) -> bool {
    (3..=7).all(|reg| request.r(reg) == KERNEL_PAGE_SHIFT) && request.r(9) == spe_type
}

/// Hypercall 57: a new type 0 or type 1 logical SPE.
///
/// The answer gives these outputs:
/// - r4 to r6: the priv2 area, the problem state area and the local
///   store, in the SPE's area;
/// - r7: 0;
/// - r8: the shadow page;
/// - r9: the spe id;
/// - r10: 0.
///
/// The area takes the partition's next free region address, and the
/// shadow page takes the next free one after it. Each address skips the
/// addresses in `held`; see [`CounterDraw`]. The area and the shadow page
/// have different sizes, so their addresses never match. The shadow page
/// gets the next page of CellGov's shadow page storage. The answer carries
/// these changes, and the hypervisor keeps each:
/// - the SPE;
/// - the shadow page's counter value;
/// - the SPE's irq outlets of classes 0 to 2, unconnected, with the ids
///   of the kernel's call in [`GAME_OS_SPE_CALLS`].
///
/// [`GAME_OS_SPE_CALLS`]: cellgov_ps3_abi::lv1::spe::GAME_OS_SPE_CALLS
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives the spe id for the call's address at `firmware`;
/// - the call passes other inputs than the kernel's call at that address;
/// - r8 names no address space that the hypervisor constructed;
/// - no source gives the object ids held before the kernel's first port
///   call at `firmware`;
/// - a port, an irq outlet, a logical SPE or an address space of the
///   hypervisor holds the spe id or an outlet id;
/// - an object id below the spe id is free, so lv1 would give the SPE
///   that lower id; see [`ObjectTable::check_captured`];
/// - a destruct call released the spe id, a lower id or an outlet id;
/// - the shadow page storage holds no page for one more SPE;
/// - no source gives the region counter for `firmware`;
/// - [`CounterDraw::place`] gives no address for the area or the shadow
///   page.
pub(crate) fn construct(
    request: &HypercallRequest,
    firmware: Option<&str>,
    memory: &MemoryGroupState,
    table: ObjectTable<'_>,
    held: &HeldRegions,
) -> HypercallDisposition {
    let spes = table.spes;
    let Some(firmware) = firmware.filter(|fw| construct_logical_spe_handler(fw).is_some()) else {
        return refuse(
            request,
            "a logical SPE construct at a firmware whose lv1 handler is not read",
        );
    };
    let Some(call) = next_call(firmware, request.pc, spes) else {
        return refuse(request, uncaptured_call(firmware, request.r(9)));
    };
    if !kernel_inputs(request, call.spe_type) {
        return refuse(
            request,
            "a logical SPE construct with inputs that the kernel's call does not pass",
        );
    }
    let vas_id = request.r(8);
    if memory.spaces().space(vas_id).is_none() {
        return refuse(
            request,
            "a logical SPE construct on a vas id that the hypervisor did not construct",
        );
    }
    if let Some(refusal) = object_id_refusal(table, firmware, call) {
        return refuse(request, refusal);
    }
    let Some(shadow_real) = shadow_page_real(spes.pages_given()) else {
        return refuse(
            request,
            "a logical SPE construct past CellGov's shadow page storage",
        );
    };
    let Some(mut draw) = CounterDraw::of(memory.regions(), firmware) else {
        return refuse(
            request,
            "a logical SPE construct at a firmware whose region counter no source gives",
        );
    };
    let area = match draw.place(LOGICAL_SPE_AREA_SIZE, held) {
        Ok(placement) => placement.address,
        Err(missing) => return refuse(request, missing.what()),
    };
    let (shadow, shadow_counter) = match draw.place(1 << SHADOW_PAGE_SHIFT, held) {
        Ok(placement) => (placement.address, placement.counter),
        Err(missing) => return refuse(request, missing.what()),
    };
    let outputs = [
        area + LOGICAL_SPE_PRIV2_OFFSET,
        area + LOGICAL_SPE_PROBLEM_OFFSET,
        area,
        0,
        shadow,
        call.id,
    ];
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), outputs);
    answer.push_change(SpeChange::Constructed(LogicalSpe {
        id: call.id,
        spe_type: call.spe_type,
        vas_id,
        area,
        shadow,
        shadow_real,
    }));
    answer.push_change(MemoryChange::CounterTaken(shadow_counter));
    for outlet in call.outlets {
        answer.push_change(InterruptChange::OutletConstructed(EventReceivePort::new(
            outlet,
        )));
    }
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/construct_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/construct_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/construct_capture_tests.rs"]
pub(super) mod capture_tests;

#[cfg(test)]
#[path = "tests/construct_shadow_tests.rs"]
mod shadow_tests;

#[cfg(test)]
#[path = "tests/construct_outlet_tests.rs"]
mod outlet_tests;

#[cfg(test)]
#[path = "tests/construct_wrap_tests.rs"]
mod wrap_tests;

#[cfg(test)]
#[path = "tests/construct_lower_id_tests.rs"]
mod lower_id_tests;

#[cfg(test)]
#[path = "tests/construct_destroyed_tests.rs"]
mod destroyed_tests;

#[cfg(test)]
#[path = "tests/construct_type_tests.rs"]
mod type_tests;

#[cfg(test)]
#[path = "tests/construct_type_0_tests.rs"]
mod type_0_tests;
