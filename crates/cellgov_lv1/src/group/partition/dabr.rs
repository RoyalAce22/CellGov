//! Hypercall 96, `set_dabr`: lv1 sets the data address breakpoint of
//! the calling thread. The hypervisor keeps each thread's DABR and DABRX
//! values.
//!
//! lv1 writes the DABR and DABRX of the thread that makes the call; see
//! [`cellgov_ps3_abi::lv1::dabr`]. So the handler reads
//! [`HypercallRequest::thread`].
//!
//! After a `set_dabr` call, the runtime gives the calling unit the values
//! that the state keeps for its thread. CellGov's PPU compares the unit's
//! loads and stores with them.

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::SET_DABR;
use cellgov_ps3_abi::lv1::dabr::{set_dabr_accepts, set_dabr_handler, SET_DABR_DABRX_R3};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::{PartitionChange, DABR_SOURCE};
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: SET_DABR,
    name: "set_dabr",
    cost: None,
    handler: |request, input| set_dabr(request, input.firmware),
}];

/// The DABR and DABRX values that lv1 set for one PPE hardware thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DabrSetting {
    /// The PPE hardware thread that made the call.
    pub thread: u8,
    /// The DABR value, from r3.
    pub dabr: u64,
    /// The DABRX value, from r4.
    pub dabrx: u64,
}

/// Fields 1 and 2: the DABR and DABRX values.
impl LaneValue for DabrSetting {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.dabr);
        lanes.lane(2, 0, self.dabrx);
    }
}

/// The DABR and DABRX values of each thread that `set_dabr` set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DabrState {
    settings: BTreeMap<u8, (u64, u64)>,
}

impl DabrState {
    /// The values of the thread `thread`, or `None` when no call set
    /// them.
    pub fn thread(&self, thread: u8) -> Option<DabrSetting> {
        self.settings
            .get(&thread)
            .map(|&(dabr, dabrx)| DabrSetting {
                thread,
                dabr,
                dabrx,
            })
    }

    /// Keeps `setting` in place of the thread's earlier values.
    pub(crate) fn set(&mut self, setting: DabrSetting) {
        self.settings
            .insert(setting.thread, (setting.dabr, setting.dabrx));
    }

    /// The sync-state terms of the values.
    ///
    /// Each thread with values is one object of the lane source
    /// `DABR_SOURCE`, keyed by its thread number. A state with no values
    /// adds no term.
    pub fn sync_term(&self) -> u128 {
        self.settings
            .iter()
            .fold(0u128, |sum, (&thread, &(dabr, dabrx))| {
                let setting = DabrSetting {
                    thread,
                    dabr,
                    dabrx,
                };
                sum.wrapping_add(lanes::value_term(DABR_SOURCE, u64::from(thread), &setting))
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

/// Hypercall 96: sets the DABR to r3 and the DABRX to r4 for the calling
/// thread.
///
/// For an r4 that lv1 accepts, the answer is r3 = 0 with r4 to r10
/// cleared. The answer carries the thread's new values, and the
/// hypervisor keeps them. lv1 does not check r3.
///
/// Any other r4 gets [`SET_DABR_DABRX_R3`] with r4 to r10 cleared, and no
/// value changes.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the request names no hardware thread.
pub(crate) fn set_dabr(request: &HypercallRequest, firmware: Option<&str>) -> HypercallDisposition {
    if firmware.and_then(set_dabr_handler).is_none() {
        return refuse(
            request,
            "a set_dabr at a firmware whose lv1 handler is not read",
        );
    }
    let (dabr, dabrx) = (request.r(3), request.r(4));
    if !set_dabr_accepts(dabrx) {
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(SET_DABR_DABRX_R3, []));
    }
    let Some(thread) = request.thread else {
        return refuse(
            request,
            "a set_dabr from a unit that names no hardware thread",
        );
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(PartitionChange::DabrSet(DabrSetting {
        thread,
        dabr,
        dabrx,
    }));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/dabr_tests.rs"]
mod tests;
