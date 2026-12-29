//! The logical SPE group's registration, its state and the changes an
//! answer carries to it.

use cellgov_mem::scheme::{HashedSurface, Stamp};

use super::authenticate::{self, SpeRequest};
use super::clear_status;
use super::construct::{self, LogicalSpe, LogicalSpeState};
use super::destruct;
use super::disable_execution;
use super::enable::{self, EnabledSpe, EnabledSpeState};
use super::interrupt_mask::{self, InterruptMask, InterruptMaskState};
use super::interrupt_status;
use super::irq_outlet;
use super::mfc_control;
use super::run_timeout::{self, RunTimeout, RunTimeoutState};
use super::segment_load::{SegmentChange, SegmentLoadState};
use super::sent_interrupt::{SentInterruptState, SpeInterruptClass};
use super::slb::{self, SpeSlbEntry, SpeSlbState};
use super::tlb;
use super::transition_notifier::{self, TransitionNotifier, TransitionNotifierState};
use crate::group::state::StateChange;
use crate::group::table::Group;

/// The logical SPE group's registration.
#[allow(
    clippy::single_range_in_vec_init,
    reason = "`lanes` is the list of the group's lane ranges, and this group has one range"
)]
pub(crate) const GROUP: Group = Group {
    name: "spe",
    hypercalls: &[
        construct::HYPERCALLS,
        irq_outlet::HYPERCALLS,
        transition_notifier::HYPERCALLS,
        run_timeout::HYPERCALLS,
        interrupt_mask::HYPERCALLS,
        enable::HYPERCALLS,
        destruct::HYPERCALLS,
        authenticate::HYPERCALLS,
        disable_execution::HYPERCALLS,
        clear_status::HYPERCALLS,
        interrupt_status::HYPERCALLS,
        slb::HYPERCALLS,
        tlb::HYPERCALLS,
        mfc_control::HYPERCALLS,
    ],
    lanes: &[192..=207],
    hashed_surfaces: &[
        HashedSurface {
            name: "the logical SPEs",
            source: Some(LOGICAL_SPE_SOURCE),
            stamp: Stamp::Version(27),
        },
        HashedSurface {
            name: "the transition notifier of each logical SPE",
            source: Some(LOGICAL_SPE_NOTIFIER_SOURCE),
            stamp: Stamp::Version(27),
        },
        HashedSurface {
            name: "the run time limit of each logical SPE",
            source: Some(LOGICAL_SPE_RUN_TIMEOUT_SOURCE),
            stamp: Stamp::Version(28),
        },
        HashedSurface {
            name: "the interrupt mask of each class of each logical SPE",
            source: Some(LOGICAL_SPE_INTERRUPT_MASK_SOURCE),
            stamp: Stamp::Version(28),
        },
        HashedSurface {
            name: "the regions of each destroyed logical SPE",
            source: Some(LOGICAL_SPE_DESTROYED_SOURCE),
            stamp: Stamp::Version(43),
        },
        HashedSurface {
            name: "the physical SPU of each enabled logical SPE",
            source: Some(LOGICAL_SPE_ENABLED_SOURCE),
            stamp: Stamp::Version(50),
        },
        HashedSurface {
            name: "the request of each running type 1 logical SPE",
            source: Some(SPE_REQUEST_SOURCE),
            stamp: Stamp::Version(52),
        },
        HashedSurface {
            name: "the SLB entries of each logical SPE",
            source: Some(LOGICAL_SPE_SLB_SOURCE),
            stamp: Stamp::Version(51),
        },
        HashedSurface {
            name: "the program segment request of each running type 1 logical SPE",
            source: Some(SPE_SEGMENT_LOAD_SOURCE),
            stamp: Stamp::Version(52),
        },
        HashedSurface {
            name: "each interrupt class whose physical SPU sent its packet",
            source: Some(LOGICAL_SPE_SENT_INTERRUPT_SOURCE),
            stamp: Stamp::Version(54),
        },
    ],
};

/// The lane source of the logical SPEs the hypervisor constructed, one
/// object per SPE in spe id order.
pub(crate) const LOGICAL_SPE_SOURCE: u8 = 192;

/// The lane source of the transition notifiers of the logical SPEs, one
/// object per notifier in spe id order.
pub(crate) const LOGICAL_SPE_NOTIFIER_SOURCE: u8 = 193;

/// The lane source of the run time limits of the logical SPEs, one object
/// per limit that is not 0, in spe id order.
pub(crate) const LOGICAL_SPE_RUN_TIMEOUT_SOURCE: u8 = 194;

/// The lane source of the interrupt masks of the logical SPEs, one object
/// per mask that is not 0, in spe id and class order.
pub(crate) const LOGICAL_SPE_INTERRUPT_MASK_SOURCE: u8 = 195;

/// The lane source of the logical SPEs that a destruct call destroyed,
/// one object per SPE in spe id order.
pub(crate) const LOGICAL_SPE_DESTROYED_SOURCE: u8 = 196;

/// The lane source of the enabled logical SPEs, one object per SPE in spe
/// id order.
pub(crate) const LOGICAL_SPE_ENABLED_SOURCE: u8 = 197;

/// The lane source of the requests of the running type 1 logical SPEs, one
/// object per request in spe id order.
pub(crate) const SPE_REQUEST_SOURCE: u8 = 199;

/// The lane source of the SLB entries of the logical SPEs, one object per
/// entry that is not 0, in spe id and index order.
pub(crate) const LOGICAL_SPE_SLB_SOURCE: u8 = 198;

/// The lane source of the program segment requests of the running type 1
/// logical SPEs, one object per request in spe id order.
pub(crate) const SPE_SEGMENT_LOAD_SOURCE: u8 = 200;

/// The lane source of the interrupt classes whose physical SPU sent its
/// packet, one object per class in spe id and class order.
pub(crate) const LOGICAL_SPE_SENT_INTERRUPT_SOURCE: u8 = 201;

/// The logical SPE group's state; each accessor gives one part of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpeState {
    spes: LogicalSpeState,
    notifiers: TransitionNotifierState,
    timeouts: RunTimeoutState,
    masks: InterruptMaskState,
    enabled: EnabledSpeState,
    slb: SpeSlbState,
    segments: SegmentLoadState,
    sent: SentInterruptState,
}

impl SpeState {
    /// The partition's logical SPEs.
    pub fn spes(&self) -> &LogicalSpeState {
        &self.spes
    }

    /// The transition notifier of each logical SPE.
    pub fn notifiers(&self) -> &TransitionNotifierState {
        &self.notifiers
    }

    /// The run time limit of each logical SPE.
    pub fn timeouts(&self) -> &RunTimeoutState {
        &self.timeouts
    }

    /// The interrupt mask of each class of each logical SPE.
    pub fn masks(&self) -> &InterruptMaskState {
        &self.masks
    }

    /// The physical SPU of each enabled logical SPE, and the request of
    /// each running type 1 SPE.
    pub fn enabled(&self) -> &EnabledSpeState {
        &self.enabled
    }

    /// The SLB entries of each logical SPE.
    pub fn slb(&self) -> &SpeSlbState {
        &self.slb
    }

    /// The program segment request of each running type 1 SPE, step by step.
    pub fn segments(&self) -> &SegmentLoadState {
        &self.segments
    }

    /// Each interrupt class whose physical SPU sent its packet since the
    /// last store to the status register of the class.
    pub fn sent(&self) -> &SentInterruptState {
        &self.sent
    }

    /// Applies `change` to the state.
    pub(crate) fn apply(&mut self, change: SpeChange) {
        match change {
            SpeChange::Constructed(spe) => self.spes.construct(spe),
            SpeChange::Destructed(id) => {
                debug_assert!(
                    !self.notifiers.notifiers().contains_key(&id),
                    "a destruct of SPE {id}, which holds a transition notifier"
                );
                self.spes.destruct(id);
                self.timeouts.remove_spe(id);
                self.masks.remove_spe(id);
                self.enabled.remove_spe(id);
                self.slb.remove_spe(id);
                self.sent.remove_spe(id);
            }
            SpeChange::NotifierSet(notifier) => self.notifiers.set(notifier),
            SpeChange::NotifierCleared(spe) => self.notifiers.clear(spe),
            SpeChange::RunTimeoutSet(timeout) => self.timeouts.set(timeout),
            SpeChange::InterruptMaskSet(mask) => self.masks.set(mask),
            SpeChange::Enabled(enabled) => self.enabled.set(enabled),
            SpeChange::RequestStarted(request) => self.enabled.start(request),
            SpeChange::SlbEntrySet(entry) => self.slb.set(entry),
            SpeChange::Segment(change) => {
                if let SegmentChange::Ended(spe) = change {
                    self.enabled.end(spe);
                }
                self.segments.apply(change);
            }
            SpeChange::InterruptSent(class) => self.sent.send(class),
            SpeChange::InterruptRearmed(class) => self.sent.rearm(class),
        }
    }

    /// The sum of the sync-state terms of each part of the state.
    pub fn sync_term(&self) -> u128 {
        self.spes
            .sync_term()
            .wrapping_add(self.notifiers.sync_term())
            .wrapping_add(self.timeouts.sync_term())
            .wrapping_add(self.masks.sync_term())
            .wrapping_add(self.enabled.sync_term())
            .wrapping_add(self.slb.sync_term())
            .wrapping_add(self.segments.sync_term())
            .wrapping_add(self.sent.sync_term())
    }
}

/// A change to the logical SPE group's state that an answer carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpeChange {
    /// The call constructed this logical SPE.
    Constructed(LogicalSpe),
    /// The call destroyed the SPE with this spe id. It also removed the
    /// SPE's run time limit, interrupt masks, sent interrupts and SLB
    /// entries, and took back its physical SPU. The state keeps the SPE's
    /// regions as destroyed. The interrupt group's
    /// `InterruptChange::IdReleased` keeps the id as released.
    Destructed(u64),
    /// The call gave an SPE this transition notifier.
    NotifierSet(TransitionNotifier),
    /// The call removed the transition notifier of the SPE with this spe
    /// id.
    NotifierCleared(u64),
    /// The call gave an SPE this run time limit.
    RunTimeoutSet(RunTimeout),
    /// The call gave a class of an SPE this interrupt mask.
    InterruptMaskSet(InterruptMask),
    /// The call gave an SPE this physical SPU.
    Enabled(EnabledSpe),
    /// The call started this request on a type 1 SPE.
    RequestStarted(SpeRequest),
    /// The call gave an SPE this SLB entry.
    SlbEntrySet(SpeSlbEntry),
    /// A change to the program segment request of a type 1 SPE.
    /// [`SegmentChange::Ended`] also ends the SPE's request.
    Segment(SegmentChange),
    /// The physical SPU of an SPE sent the interrupt packet of this class.
    InterruptSent(SpeInterruptClass),
    /// The call stored to the interrupt status register of this class of an
    /// SPE's physical SPU, which can then send another packet.
    InterruptRearmed(SpeInterruptClass),
}

impl From<SpeChange> for StateChange {
    fn from(change: SpeChange) -> Self {
        StateChange::Spe(Box::new(change))
    }
}
