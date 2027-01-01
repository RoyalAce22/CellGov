//! Hypercall 62, `set_slb_for_logical_spu`, and the segment lookaside
//! buffer (SLB) entries that the hypervisor keeps for each logical SPE.
//!
//! lv1 keeps the entries in the SPE object, and writes them to the
//! physical SPU when it starts the SPE; see
//! [`cellgov_ps3_abi::lv1::spe::slb`].

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::SET_SLB_FOR_LOGICAL_SPU;
use cellgov_ps3_abi::lv1::spe::slb::{
    spe_slb_entry_matches, spe_slb_handler, SET_SPE_SLB_INDEX_R3, SET_SPE_SLB_NO_ENTRY_R3,
    SET_SPE_SLB_OPERATION_R3, SPE_SLB_CLEAR_ENTRY, SPE_SLB_ENTRIES, SPE_SLB_INVALIDATE_ALL,
    SPE_SLB_INVALIDATE_ENTRY, SPE_SLB_WRITE_ENTRY,
};
use cellgov_ps3_abi::lv1::spe::{LOGICAL_SPE_TYPE_0, LOGICAL_SPE_TYPE_1, LOGICAL_SPE_TYPE_2};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::{SpeChange, LOGICAL_SPE_SLB_SOURCE};
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: SET_SLB_FOR_LOGICAL_SPU,
    name: "set_slb_for_logical_spu",
    cost: None,
    handler: |request, input| {
        let table = ObjectTable {
            ports: input.groups.interrupt().ports(),
            spes: input.groups.spe().spes(),
            spaces: input.groups.memory().spaces(),
        };
        set_slb(request, input.firmware, &table, input.groups.spe().slb())
    },
}];

/// One SLB entry of one logical SPE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeSlbEntry {
    /// The spe id.
    pub spe: u64,
    /// The index of the entry, 0 to 7.
    pub index: u64,
    /// The ESID doubleword, from r6 of the call.
    pub esid: u64,
    /// The VSID doubleword, from r7 of the call.
    pub vsid: u64,
}

/// Fields 1 to 4: the spe id, the index, the ESID doubleword and the VSID
/// doubleword.
impl LaneValue for SpeSlbEntry {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.spe);
        lanes.lane(2, 0, self.index);
        lanes.lane(3, 0, self.esid);
        lanes.lane(4, 0, self.vsid);
    }
}

/// The SLB entries of each logical SPE, by spe id and index.
///
/// An index with no entry holds two doublewords of 0, as
/// `construct_logical_spe` leaves it. An entry of two zeros is not kept,
/// so a cleared index and an index that no call wrote give the same state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpeSlbState {
    entries: BTreeMap<(u64, u64), SpeSlbEntry>,
}

impl SpeSlbState {
    /// Each entry that is not 0, by its spe id and index.
    pub fn entries(&self) -> &BTreeMap<(u64, u64), SpeSlbEntry> {
        &self.entries
    }

    /// Keeps `entry` in place of the entry of its SPE and index.
    pub(crate) fn set(&mut self, entry: SpeSlbEntry) {
        if entry.esid == 0 && entry.vsid == 0 {
            self.entries.remove(&(entry.spe, entry.index));
        } else {
            self.entries.insert((entry.spe, entry.index), entry);
        }
    }

    /// Removes each entry of the SPE with the spe id `spe`, which a
    /// destruct call destroyed.
    pub(crate) fn remove_spe(&mut self, spe: u64) {
        self.entries.retain(|&(id, _), _| id != spe);
    }

    /// The sync-state terms of the entries.
    ///
    /// Each entry is one object of the lane source
    /// `LOGICAL_SPE_SLB_SOURCE`, keyed by its position in spe id and index
    /// order. A state with no entry adds no term.
    pub fn sync_term(&self) -> u128 {
        (0u64..)
            .zip(self.entries.values())
            .fold(0u128, |sum, (object, entry)| {
                sum.wrapping_add(lanes::value_term(LOGICAL_SPE_SLB_SOURCE, object, entry))
            })
    }
}

fn status(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what: unmodelled(what),
    })
}

/// Hypercall 62: the operation r4 changes the SLB entries of the SPE r3,
/// with r4 to r10 cleared.
///
/// The answers, in lv1's order:
/// - r4 is above [`SPE_SLB_INVALIDATE_ENTRY`]:
///   [`SET_SPE_SLB_OPERATION_R3`].
/// - r5 is at or above [`SPE_SLB_ENTRIES`]: [`SET_SPE_SLB_INDEX_R3`]. lv1
///   makes this check for the operations that do not use r5 too.
/// - r3 names an event receive port, an irq outlet, an address space, the
///   logical PPE or a released id: [`SET_SPE_SLB_NO_ENTRY_R3`].
/// - r3 names a type 0 SPE, enabled or not: [`SET_SPE_SLB_NO_ENTRY_R3`].
/// - r3 names a type 1 or type 2 SPE: success, and the entries change.
///
/// lv1 first tests the repository node `sys.lv1.iso_enbl` of the calling
/// partition. The GameOS partition passes the test.
///
/// For an SPE that runs a request, lv1 also writes the SLB registers of the
/// physical SPU. CellGov holds none of those registers, and its SPE
/// translates with the entries that this call keeps. The kernel cannot read
/// the registers: `write_htab_entry` refuses a page in that SPE's area.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - the SPE has a type above 2, for which lv1 has no worker.
///
/// Facts: `hcall:set_slb_for_logical_spu`, `topic:lv1.repository.isolation_enable`.
fn set_slb(
    request: &HypercallRequest,
    firmware: Option<&str>,
    table: &ObjectTable<'_>,
    slb: &SpeSlbState,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| spe_slb_handler(fw).is_some()) else {
        return refuse(
            request,
            "an SPE SLB call at a firmware whose lv1 handler is not read",
        );
    };
    let (operation, index, operand) = (request.r(4), request.r(5), request.r(6));
    if operation > SPE_SLB_INVALIDATE_ENTRY {
        return status(SET_SPE_SLB_OPERATION_R3);
    }
    if index >= SPE_SLB_ENTRIES {
        return status(SET_SPE_SLB_INDEX_R3);
    }
    let spe = match table.held(firmware, request.r(3)) {
        Some(HeldObject::Spe(spe)) => spe,
        Some(_) => return status(SET_SPE_SLB_NO_ENTRY_R3),
        None => {
            return refuse(
                request,
                "an SPE SLB call whose spe id names no object CellGov holds",
            )
        }
    };
    match spe.spe_type {
        LOGICAL_SPE_TYPE_0 => return status(SET_SPE_SLB_NO_ENTRY_R3),
        LOGICAL_SPE_TYPE_1 | LOGICAL_SPE_TYPE_2 => {}
        _ => {
            return refuse(
                request,
                "an SPE SLB call on an SPE of a type with no lv1 worker",
            )
        }
    }
    let written = |index, esid, vsid| SpeSlbEntry {
        spe: spe.id,
        index,
        esid,
        vsid,
    };
    let held = slb
        .entries()
        .range((spe.id, 0)..(spe.id, SPE_SLB_ENTRIES))
        .map(|(_, entry)| entry);
    let entries: Vec<SpeSlbEntry> = match operation {
        SPE_SLB_WRITE_ENTRY => vec![written(index, operand, request.r(7))],
        SPE_SLB_CLEAR_ENTRY => vec![written(index, 0, 0)],
        SPE_SLB_INVALIDATE_ALL => held.map(|entry| written(entry.index, 0, 0)).collect(),
        _ => held
            .filter(|entry| spe_slb_entry_matches(entry.esid, entry.vsid, operand))
            .map(|entry| written(entry.index, 0, 0))
            .collect(),
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    for entry in entries {
        answer.push_change(SpeChange::SlbEntrySet(entry));
    }
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/slb_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/slb_hash_tests.rs"]
mod hash_tests;
