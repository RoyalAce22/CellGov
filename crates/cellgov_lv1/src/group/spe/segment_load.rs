//! The program segment request of each running type 1 SPE, step by step.
//!
//! CellGov runs no program on the SPE. It keeps the point that the request
//! reached, the encrypted bytes so far, and the two parts of the SPE that
//! the guest reads while the request runs: the class 2 interrupt status and
//! the outbound interrupt mailbox. See
//! [`cellgov_ps3_abi::lv1::spe::segment_request`] for the exchange.

use std::collections::BTreeMap;
use std::fmt;

use cellgov_diag::Gap;
use cellgov_event::UnitId;
use cellgov_mem::hash::Fnv1aHasher;
use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::AUTHENTICATE_PROGRAM_SEGMENT;
use cellgov_ps3_abi::lv2::spu::raw_spu::INT_STAT_MAILBOX;
use cellgov_time::{usec_to_ticks, GuestTicks, TICKS_PER_TB_TICK};

use super::segment_service::SegmentRequest;
use super::{SpeRequest, SPE_SEGMENT_LOAD_SOURCE};
use crate::answer::HypercallRefusal;
use crate::request::HypercallRequest;

/// The guest time that the SPE takes from the call to its first event, and
/// from a command to the event of its block.
///
/// No source gives the time on the console. CellGov declares this value. It
/// is longer than the kernel's own work between the start of a step and its
/// wait, so the kernel waits when the event comes. It does not depend on
/// the size of the block.
pub(crate) const STEP_TIME: GuestTicks = GuestTicks::new(usec_to_ticks(100));

/// Guest bytes whose debug form gives their number alone.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct HeldBytes(pub(super) Vec<u8>);

impl fmt::Debug for HeldBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} bytes", self.0.len())
    }
}

/// What the SPE of a request does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentStep {
    /// The SPE reads the parameter block and the header, and gives its
    /// first event at the time.
    Open(GuestTicks),
    /// The SPE waits until the guest queues the next command.
    Wait,
    /// The SPE serves the command at an effective address, and gives the
    /// event of its block at the time.
    Block {
        /// The effective address of the command.
        command: u64,
        /// The time of the event.
        due: GuestTicks,
    },
}

/// The program segment request that one type 1 SPE runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentLoad {
    spe: u64,
    block: u64,
    unit: UnitId,
    pc: u64,
    run_limit: Option<GuestTicks>,
    pub(super) step: SegmentStep,
    pub(super) last_command: u64,
    pub(super) request: Option<SegmentRequest>,
    pub(super) data: HeldBytes,
    digest: Fnv1aHasher,
    pub(super) status: u64,
    pub(super) mailbox: Option<u32>,
}

impl SegmentLoad {
    /// The load that `call`, a hypercall 99 that lv1 accepts, starts on an
    /// SPE with the run time limit `limit`, a time base count.
    ///
    /// lv1 arms no timer for the limit 0. It adds another limit to the time
    /// base as a signed number, so a negative limit is over at the call.
    ///
    /// Facts: `lv1.spe.run_timeout_of_a_type_1_spe.15`, `lv1.spe.logical_spu_run_timeout_deadline_saturates`.
    pub(super) fn started(call: &HypercallRequest, limit: u64) -> Self {
        let length = u64::try_from(limit.cast_signed()).unwrap_or(0);
        let length = GuestTicks::new(length.saturating_mul(TICKS_PER_TB_TICK));
        Self {
            spe: call.r(3),
            block: call.r(4),
            unit: call.unit,
            pc: call.pc,
            run_limit: (limit != 0).then(|| call.tick.saturating_add(length)),
            step: SegmentStep::Open(call.tick.saturating_add(STEP_TIME)),
            last_command: 0,
            request: None,
            data: HeldBytes::default(),
            digest: Fnv1aHasher::new(),
            status: 0,
            mailbox: None,
        }
    }

    /// The spe id and the parameter block's address.
    pub fn request(&self) -> SpeRequest {
        SpeRequest {
            spe: self.spe,
            block: self.block,
        }
    }

    /// What the SPE does next.
    pub fn step(&self) -> SegmentStep {
        self.step
    }

    /// The time of the load's next event, or `None` while the SPE waits for
    /// a command.
    pub fn due(&self) -> Option<GuestTicks> {
        match self.step {
            SegmentStep::Open(due) | SegmentStep::Block { due, .. } => Some(due),
            SegmentStep::Wait => None,
        }
    }

    /// The time at which lv1's run time limit ends the request, or `None`
    /// for an SPE with no limit.
    pub(crate) fn run_limit(&self) -> Option<GuestTicks> {
        self.run_limit
    }

    /// Whether lv1's run time limit ends the request at or before `tick`.
    pub(super) fn is_over_limit(&self, tick: GuestTicks) -> bool {
        self.run_limit.is_some_and(|limit| limit <= tick)
    }

    /// The refusal of this load for the case `what`, which names its
    /// hypercall 99.
    pub(crate) fn refusal(&self, what: Gap) -> HypercallRefusal {
        HypercallRefusal::UnmodelledInput {
            number: AUTHENTICATE_PROGRAM_SEGMENT,
            unit: self.unit,
            pc: self.pc,
            what,
        }
    }
}

/// Fields 1 to 11, one lane each:
/// 1. the spe id;
/// 2. the step: 0 for the start, 1 for the wait and 2 for a block;
/// 3. the time of the next event, or 0;
/// 4. the address of the command that the SPE serves, or 0;
/// 5. the address of the last served command, or 0;
/// 6. the number of encrypted bytes;
/// 7. a digest of the parameter block, the header and the encrypted bytes;
/// 8. the class 2 status;
/// 9. 1 when the mailbox holds a word;
/// 10. that word, or 0;
/// 11. the time at which the run time limit ends the request, or 0.
///
/// The unit and the pc of the call only name a refusal. The parameter
/// block's address is in the lanes of [`SpeRequest`].
impl LaneValue for SegmentLoad {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        let (step, due, command) = match self.step {
            SegmentStep::Open(due) => (0, due.raw(), 0),
            SegmentStep::Wait => (1, 0, 0),
            SegmentStep::Block { command, due } => (2, due.raw(), command),
        };
        let values = [
            self.spe,
            step,
            due,
            command,
            self.last_command,
            self.data.0.len() as u64,
            self.digest.finish(),
            self.status,
            u64::from(self.mailbox.is_some()),
            u64::from(self.mailbox.unwrap_or(0)),
            self.run_limit.map_or(0, GuestTicks::raw),
        ];
        for (field, value) in (1u8..).zip(values) {
            lanes.lane(field, 0, value);
        }
    }
}

/// A change to the program segment requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentChange {
    /// Hypercall 99 started this load.
    Started(Box<SegmentLoad>),
    /// The SPE read the parameter block and the header, and the service
    /// accepted the request.
    Opened {
        /// The spe id.
        spe: u64,
        /// What the SPE read.
        request: Box<SegmentRequest>,
    },
    /// The SPE found the next command.
    CommandFound {
        /// The spe id.
        spe: u64,
        /// The effective address of the command.
        command: u64,
        /// The time of the event of its block.
        due: GuestTicks,
    },
    /// The SPE took the block of the command that it served, and waits for
    /// the next one.
    BlockTaken {
        /// The spe id.
        spe: u64,
        /// The encrypted bytes of the block.
        data: HeldBytes,
    },
    /// The SPE wrote this word to its outbound interrupt mailbox.
    MailboxWritten {
        /// The spe id.
        spe: u64,
        /// The word.
        word: u32,
    },
    /// The guest read the outbound interrupt mailbox of this SPE.
    MailboxRead(u64),
    /// The guest cleared bits of the class 2 status of an SPE.
    StatusCleared {
        /// The spe id.
        spe: u64,
        /// The bits.
        bits: u64,
    },
    /// The request of this SPE ended.
    Ended(u64),
}

/// The program segment request of each running type 1 SPE, by spe id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SegmentLoadState {
    loads: BTreeMap<u64, SegmentLoad>,
}

impl SegmentLoadState {
    /// Each load, by its spe id.
    pub fn loads(&self) -> &BTreeMap<u64, SegmentLoad> {
        &self.loads
    }

    /// The load with the earliest event, and the event's time. The lowest
    /// spe id is first among equal times.
    pub(crate) fn next(&self) -> Option<(GuestTicks, &SegmentLoad)> {
        self.loads
            .values()
            .filter_map(|load| Some((load.due()?, load)))
            .min_by_key(|&(due, _)| due)
    }

    /// The time of the next event of a load, or `None` when no load has one.
    pub fn next_event(&self) -> Option<GuestTicks> {
        self.next().map(|(due, _)| due)
    }

    /// Whether an SPE waits for the guest to queue a command.
    pub fn waits_for_command(&self) -> bool {
        self.loads
            .values()
            .any(|load| load.step == SegmentStep::Wait)
    }

    /// Applies `change`.
    ///
    /// Each caller takes the SPE of a change from a load that the state
    /// holds, apart from [`SegmentChange::Started`]. A change of an SPE with
    /// no load does nothing in a release build.
    ///
    /// # Panics
    ///
    /// Panics in a debug build at a change of an SPE with no load.
    pub(super) fn apply(&mut self, change: SegmentChange) {
        let spe = match &change {
            SegmentChange::Started(load) => load.spe,
            SegmentChange::Opened { spe, .. }
            | SegmentChange::CommandFound { spe, .. }
            | SegmentChange::BlockTaken { spe, .. }
            | SegmentChange::MailboxWritten { spe, .. }
            | SegmentChange::MailboxRead(spe)
            | SegmentChange::StatusCleared { spe, .. }
            | SegmentChange::Ended(spe) => *spe,
        };
        debug_assert!(
            matches!(change, SegmentChange::Started(_)) || self.loads.contains_key(&spe),
            "a change to the program segment request of SPE {spe}, which runs none"
        );
        match change {
            SegmentChange::Started(load) => {
                self.loads.insert(spe, *load);
                return;
            }
            SegmentChange::Ended(_) => {
                self.loads.remove(&spe);
                return;
            }
            _ => {}
        }
        let Some(load) = self.loads.get_mut(&spe) else {
            return;
        };
        match change {
            SegmentChange::Started(_) | SegmentChange::Ended(_) => {}
            SegmentChange::Opened { request, .. } => {
                load.digest.write(request.parameters());
                load.digest.write(request.header());
                load.request = Some(*request);
                load.step = SegmentStep::Wait;
            }
            SegmentChange::CommandFound { command, due, .. } => {
                load.step = SegmentStep::Block { command, due };
            }
            SegmentChange::BlockTaken { data, .. } => {
                if let SegmentStep::Block { command, .. } = load.step {
                    load.last_command = command;
                }
                load.digest.write(&data.0);
                load.data.0.extend_from_slice(&data.0);
                load.step = SegmentStep::Wait;
            }
            SegmentChange::MailboxWritten { word, .. } => {
                load.mailbox = Some(word);
                load.status |= INT_STAT_MAILBOX;
            }
            SegmentChange::MailboxRead(_) => load.mailbox = None,
            SegmentChange::StatusCleared { bits, .. } => load.status &= !bits,
        }
    }

    /// The sync-state terms of the loads.
    ///
    /// Each load is one object of the lane source `SPE_SEGMENT_LOAD_SOURCE`,
    /// keyed by its index in spe id order. A state with no load adds no term.
    pub fn sync_term(&self) -> u128 {
        (0u64..)
            .zip(self.loads.values())
            .fold(0u128, |sum, (index, load)| {
                sum.wrapping_add(lanes::value_term(SPE_SEGMENT_LOAD_SOURCE, index, load))
            })
    }
}

#[cfg(test)]
#[path = "tests/segment_load_hash_tests.rs"]
mod hash_tests;
