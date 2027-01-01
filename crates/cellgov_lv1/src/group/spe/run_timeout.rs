//! Hypercall 138, `logical_spu_set_run_timeout`, and the run time limit
//! that the hypervisor keeps for each logical SPE.
//!
//! lv1 keeps the limit at +584 of the SPE object, and the SPE's start
//! step arms a timer from it; see [`cellgov_ps3_abi::lv1::spe`].

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::LOGICAL_SPU_SET_RUN_TIMEOUT;
use cellgov_ps3_abi::lv1::spe::authenticate::SPE_RUN_TIMEOUT_WRONG_STATE_R3;
use cellgov_ps3_abi::lv1::spe::{
    logical_spe_constructed_flags, spe_run_timeout_handler, LOGICAL_SPE_TYPE_1_STATE,
    SPE_RUN_TIMEOUT_NO_ENTRY_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::{SpeChange, LOGICAL_SPE_RUN_TIMEOUT_SOURCE};
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: LOGICAL_SPU_SET_RUN_TIMEOUT,
    name: "logical_spu_set_run_timeout",
    cost: None,
    handler: |request, input| {
        let table = ObjectTable {
            ports: input.groups.interrupt().ports(),
            spes: input.groups.spe().spes(),
            spaces: input.groups.memory().spaces(),
        };
        // A running SPE passed, at its construct and at its start, each check
        // that comes before the state check.
        if input.groups.spe().enabled().requests().runs(request.r(3)) {
            return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
                SPE_RUN_TIMEOUT_WRONG_STATE_R3,
                [],
            ));
        }
        set_run_timeout(request, input.firmware, &table)
    },
}];

/// The run time limit of one logical SPE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunTimeout {
    /// The spe id.
    pub spe: u64,
    /// The limit as a time base count, which lv1 keeps at +584 of the SPE.
    pub limit: u64,
}

/// Fields 1 and 2: the spe id and the limit.
impl LaneValue for RunTimeout {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.spe);
        lanes.lane(2, 0, self.limit);
    }
}

/// The run time limit of each logical SPE, by spe id.
///
/// An SPE with no entry has the limit 0, as the type 1 worker of
/// `construct_logical_spe` leaves it. A limit of 0 removes the entry, so
/// the state is the same for an SPE that got the limit 0 and an SPE that
/// got no limit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunTimeoutState {
    timeouts: BTreeMap<u64, RunTimeout>,
}

impl RunTimeoutState {
    /// Each limit that is not 0, by its spe id.
    pub fn timeouts(&self) -> &BTreeMap<u64, RunTimeout> {
        &self.timeouts
    }

    /// Keeps `timeout` in place of the limit of its SPE.
    pub(crate) fn set(&mut self, timeout: RunTimeout) {
        if timeout.limit == 0 {
            self.timeouts.remove(&timeout.spe);
        } else {
            self.timeouts.insert(timeout.spe, timeout);
        }
    }

    /// Removes the limit of the SPE with the spe id `spe`, which a
    /// destruct call destroyed.
    pub(crate) fn remove_spe(&mut self, spe: u64) {
        self.timeouts.remove(&spe);
    }

    /// The sync-state terms of the limits.
    ///
    /// Each limit is one object of the lane source
    /// `LOGICAL_SPE_RUN_TIMEOUT_SOURCE`, keyed by its index in spe id
    /// order. A state with no limit adds no term.
    pub fn sync_term(&self) -> u128 {
        (0u64..)
            .zip(self.timeouts.values())
            .fold(0u128, |sum, (index, timeout)| {
                sum.wrapping_add(lanes::value_term(
                    LOGICAL_SPE_RUN_TIMEOUT_SOURCE,
                    index,
                    timeout,
                ))
            })
    }
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what: unmodelled(what),
    })
}

/// Hypercall 138: the SPE r3 keeps the run time limit r4, with r4 to r10
/// cleared.
///
/// The caller gives no SPE that runs a request; lv1 refuses such an SPE
/// with [`SPE_RUN_TIMEOUT_WRONG_STATE_R3`]. Another type 1 SPE that the
/// hypervisor holds passes each check of lv1's worker, call function and
/// method, and the call succeeds:
/// - its `construct_logical_spe` answer passed the worker's partition
///   check and flag check;
/// - of the calls that CellGov answers, only the start of a request
///   changes its doubleword at +184.
///
/// r3 gets [`SPE_RUN_TIMEOUT_NO_ENTRY_R3`], with r4 to r10 cleared, in
/// these cases:
/// - r3 names a port, an irq outlet, an address space, the logical PPE or
///   a released id, which fails the worker's class step;
/// - r3 names an SPE of another type than 1, whose doubleword at +192 is
///   not [`LOGICAL_SPE_TYPE_1_STATE`].
///
/// The partition's object table holds objects that the hypervisor does
/// not keep. So the call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - no read gives the doubleword at +192 of an SPE of that type;
/// - r3 names another object than a type 1 SPE, and the hypervisor never
///   held a type 1 SPE.
///
/// Facts: `topic:lv1.spe.worker_of_logical_spu_set_run_timeout`,
/// `topic:lv1.spe.worker_of_construct_logical_spe`,
/// `lv1.spe.type_doubleword_stores`.
pub(crate) fn set_run_timeout(
    request: &HypercallRequest,
    firmware: Option<&str>,
    table: &ObjectTable<'_>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| spe_run_timeout_handler(fw).is_some()) else {
        return refuse(
            request,
            "an SPE run timeout call at a firmware whose lv1 handler is not read",
        );
    };
    let type_1_spe = match table.held(firmware, request.r(3)) {
        // The constructor stores the same doubleword at +184 and at +192
        // [OFW-4.93 lv1 a:0x2FA6AC-0x2FA6B4]. No later store changes +192.
        Some(HeldObject::Spe(spe)) => {
            match logical_spe_constructed_flags(firmware, spe.spe_type) {
                Some(LOGICAL_SPE_TYPE_1_STATE) => Some(spe),
                Some(_) => None,
                None => return refuse(
                    request,
                    "an SPE run timeout call on an SPE whose type's +192 doubleword no read gives",
                ),
            }
        }
        Some(_) => None,
        None => {
            return refuse(
                request,
                "an SPE run timeout call whose spe id names no object CellGov holds",
            )
        }
    };
    let Some(spe) = type_1_spe else {
        // [OFW-4.93 lv1 a:0x31BB10-0x31BB40] Before its lookup, the worker
        // runs the caller's partition check and tests a flag of a global
        // object; a clear flag returns -16 [OFW-4.93 lv1 a:0x31BCC4-0x31BCD0].
        // A type 0 construct ignores both [OFW-4.93 lv1 a:0x31A680-0x31A698]
        // [OFW-4.93 lv1 a:0x31A794-0x31A7EC]. So only a type 1 construct
        // answer shows that both checks pass.
        if !table.spes.type_1_constructed() {
            return refuse(
                request,
                "an SPE run timeout call on an object other than a type 1 SPE before any type 1 construct answer, so the worker's flag check is not known to pass",
            );
        }
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
            SPE_RUN_TIMEOUT_NO_ENTRY_R3,
            [],
        ));
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(SpeChange::RunTimeoutSet(RunTimeout {
        spe: spe.id,
        limit: request.r(4),
    }));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/run_timeout_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/run_timeout_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/run_timeout_boot_tests.rs"]
mod boot_tests;

#[cfg(test)]
#[path = "tests/run_timeout_class_tests.rs"]
mod class_tests;
