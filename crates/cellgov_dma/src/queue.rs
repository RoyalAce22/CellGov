//! Deterministic completion queue for all SPUs' MFC commands. The commit
//! pipeline submits commands and drains completions.
//!
//! One [`DmaQueue`] holds the commands of both queues of each MFC.
//! [`DmaQueue::issuer_view`] and [`DmaQueue::proxy_view`] report the slots
//! and tags that the commands of one of them hold.
//!
//! [CBEA p:113 s:9.1.1] an invalid command or parameter suspends SPU command queue processing and raises an invalid-command interrupt.
//!
//! [CBE-Handbook p:284 s:9.8.3.1 Table 9-36] a segment fault and a protection violation do not suspend the DMA controller.
//! [CBE-Handbook p:285 s:9.8.3.1 Table 9-36] a page fault does not suspend it either.
//!
//! [CBEA p:53 s:7.1.1] unless a form says otherwise, data-transfer commands execute in any order.
//!
//! Facts: `hw.mfc.proxy_command_queue.depth`.
//
// [CBE-Handbook p:509 s:19] MFC command queues; out-of-order execution; tag-group ordering via fence/barrier.
// [CBE-Handbook p:504 s:18.10.4] 16-entry MFC SPU command queue depth.

use crate::command::{InvalidMfcCommand, MfcCommandError};
use crate::completion::DmaCompletion;
use crate::holds::{Entry, Holds};
use crate::request::{DmaRequest, MfcOrdering, MfcQueue};
use cellgov_event::UnitId;
use cellgov_mem::lanes::{source, LaneMap, LaneValue, ObjectLanes};
use cellgov_ps3_abi::hw::spu::MfcTagId;
use cellgov_time::GuestTicks;
use std::collections::BTreeMap;

/// Completion plus the inline bytes the transfer writes, if it carries
/// them.
#[derive(Debug, Clone)]
struct QueueEntry {
    completion: DmaCompletion,
    payload: Option<Vec<u8>>,
}

/// Lane fields of one queued completion:
///
/// 1. the completion time
/// 2. the direction, plus 1
/// 3. the source start
/// 4. the destination start
/// 5. the length
/// 6. the issuer
/// 7. the tag's status bit, 0 without a tag
/// 8. 1 when an inline payload is present
/// 9. the payload bytes
/// 10. the ordering, when the command sets one
/// 11. 1 for a list element with the stall-and-notify flag
/// 12. 1 for a list element that holds no command-queue slot
/// 13. 1 for a put whose source is its issuer's local store
/// 14. the MFC command word, when a program command issued the transfer
/// 15. 1 for a command of the proxy queue
impl LaneValue for QueueEntry {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        let c = self.completion;
        lanes.lane(1, 0, c.completion_time().raw());
        lanes.lane(2, 0, c.direction() as u64 + 1);
        lanes.lane(3, 0, c.source().start().raw());
        lanes.lane(4, 0, c.destination().start().raw());
        lanes.lane(5, 0, c.length());
        lanes.lane(6, 0, c.issuer().raw());
        let tag = c.request().tag_id().map_or(0, |tag| tag.status_bit());
        lanes.lane(7, 0, u64::from(tag));
        if let Some(payload) = &self.payload {
            lanes.lane(8, 0, 1);
            lanes.bytes(9, &[], payload);
        }
        let ordering = c.request().ordering();
        if ordering != MfcOrdering::None {
            lanes.lane(10, 0, ordering as u64);
        }
        if c.request().stall_notify() {
            lanes.lane(11, 0, 1);
        }
        if !c.request().holds_slot() {
            lanes.lane(12, 0, 1);
        }
        if c.request().local_store_source() {
            lanes.lane(13, 0, 1);
        }
        if let Some(word) = c.request().command_word() {
            lanes.lane(14, 0, u64::from(word));
        }
        if c.request().queue() == MfcQueue::Proxy {
            lanes.lane(15, 0, 1);
        }
    }
}

/// How far the queue got with a refused command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Reach {
    /// The queue did not reach the command.
    Queued = 0,
    /// The queue raised the command.
    Raised = 1,
    /// The command does not translate, and another translation fault of its
    /// MFC was outstanding when the queue reached it. It raises nothing.
    Stalled = 2,
}

/// A queued command the MFC refuses when it processes it.
#[derive(Debug, Clone)]
struct InvalidEntry {
    issuer: UnitId,
    queue: MfcQueue,
    command: InvalidMfcCommand,
    /// When the queue reaches the command.
    time: GuestTicks,
    reach: Reach,
    /// The ordering that the command's form sets.
    ordering: MfcOrdering,
    /// The refused transfer's [`DmaRequest::holds_slot`].
    holds_slot: bool,
    /// The refused transfer's [`DmaRequest::stall_notify`]; see
    /// [`DmaQueue::stall_notify_tags`].
    stall_notify: bool,
}

impl InvalidEntry {
    /// Whether the command waits for the restart that follows a translation
    /// fault, its own or an earlier one.
    fn awaits_translation(&self) -> bool {
        match self.reach {
            Reach::Queued => false,
            Reach::Raised => !self.command.error.suspends_queues(),
            Reach::Stalled => true,
        }
    }

    /// The status bit of the tag group the command holds outstanding. It is
    /// 0 for an immediate atomic command, and for a command whose tag is the
    /// parameter it fails on.
    ///
    /// [CBEA p:65 s:7.8] the getllar, putllc and putlluc commands have no tag.
    fn tag_bit(&self) -> u32 {
        self.tag_id().map_or(0, |tag| tag.status_bit())
    }

    /// The tag group of the command, `None` where [`Self::tag_bit`] is 0.
    fn tag_id(&self) -> Option<MfcTagId> {
        if self.command.is_immediate() {
            return None;
        }
        u8::try_from(self.command.params.tag)
            .ok()
            .and_then(MfcTagId::new)
    }
}

/// Lane fields of one invalid command:
///
/// 1. the issuer
/// 2. the tag's status bit, 0 without a valid tag
/// 3. the error code
/// 4. 1 once raised, 2 once stalled behind another translation fault
/// 5. the command word
/// 6. the time the queue reaches it
/// 7. the local-store address
/// 8. the effective address
/// 9. the size
/// 10. the tag channel value
/// 11. 1 for a refused list element with the stall-and-notify flag
/// 12. 1 for a refused list element that holds no command-queue slot
/// 13. 1 for a command of the proxy queue
/// 14. the ordering, when the command sets one
impl LaneValue for InvalidEntry {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        let params = self.command.params;
        lanes.lane(1, 0, self.issuer.raw());
        lanes.lane(2, 0, u64::from(self.tag_bit()));
        lanes.lane(3, 0, u64::from(self.command.error.code()));
        lanes.lane(4, 0, self.reach as u64);
        lanes.lane(5, 0, u64::from(self.command.word));
        lanes.lane(6, 0, self.time.raw());
        lanes.lane(7, 0, u64::from(params.lsa));
        lanes.lane(8, 0, params.ea());
        lanes.lane(9, 0, u64::from(params.size));
        lanes.lane(10, 0, u64::from(params.tag));
        if self.stall_notify {
            lanes.lane(11, 0, 1);
        }
        if !self.holds_slot {
            lanes.lane(12, 0, 1);
        }
        if self.queue == MfcQueue::Proxy {
            lanes.lane(13, 0, 1);
        }
        if self.ordering != MfcOrdering::None {
            lanes.lane(14, 0, self.ordering as u64);
        }
    }
}

/// The refused command that a queued transfer stands for, with `error`.
///
/// A transfer without an MFC command word reports the plain put or get
/// for its direction. A put from main storage reports an `lsa` of 0.
fn refused_transfer(
    c: &DmaCompletion,
    payloaded: bool,
    error: MfcCommandError,
) -> InvalidMfcCommand {
    use crate::request::DmaDirection;
    use cellgov_ps3_abi::hw::spu::{MFC_GET, MFC_PUT};
    let (word, ls, main) = match c.direction() {
        DmaDirection::Put => (
            MFC_PUT,
            (payloaded || c.request().local_store_source()).then(|| c.source()),
            c.destination(),
        ),
        DmaDirection::Get => (MFC_GET, Some(c.destination()), c.source()),
    };
    let ea = main.start().raw();
    InvalidMfcCommand {
        word: c.request().command_word().unwrap_or(word),
        params: crate::command::MfcParameters {
            // A local-store range starts below 2^32.
            lsa: ls.map_or(0, |r| r.start().raw() as u32),
            eah: (ea >> 32) as u32,
            eal: ea as u32,
            size: c.length() as u32,
            tag: c.request().tag_id().map_or(0, |t| u32::from(t.raw())),
        },
        error,
    }
}

/// A command the queue raised.
///
/// [`MfcCommandError::suspends_queues`] tells whether the error suspends
/// the queues of its issuer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaisedMfcCommand {
    /// The unit that issued the command.
    pub issuer: UnitId,
    /// The command and the check it failed.
    pub command: InvalidMfcCommand,
}

/// What the queue does with a transfer that a drain reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferReach {
    /// The transfer completes and leaves the queue.
    Complete,
    /// An address of the transfer does not translate. The transfer becomes
    /// a refused command and moves none of its bytes.
    Refuse(MfcCommandError),
    /// The transfer lands its first `front` bytes, and then becomes a
    /// refused command. A `front` of 0, or one not less than the
    /// transfer's length, lands nothing.
    RefuseAfterFront {
        /// The check the rest of the transfer failed.
        error: MfcCommandError,
        /// The bytes that land in front of the refused byte.
        front: u64,
    },
    /// The transfer stays queued as it is, and the drain ends before it.
    Hold,
}

/// What one drain of the queue did.
#[derive(Debug, Default)]
pub struct DueCommands {
    /// Transfers that completed, in queue order, each with its inline
    /// payload.
    pub completions: Vec<(DmaCompletion, Option<Vec<u8>>)>,
    /// Invalid commands the queue reached, in queue order.
    pub raised: Vec<RaisedMfcCommand>,
    /// The issuer of each command that stalled, in queue order. The command
    /// does not translate, and an earlier translation fault of the same MFC
    /// is outstanding, so the queue raises nothing.
    pub stalled: Vec<UnitId>,
    /// The landed fronts of the refused transfers, in queue order. Each has the count of `completions` that the queue reached
    /// before it, and the front of its inline payload. A front lands after
    /// those completions and before the later ones, so the bytes land in
    /// queue order.
    pub fronts: Vec<(usize, DmaCompletion, Option<Vec<u8>>)>,
}

impl DueCommands {
    /// The issuer of each command that the drain reached. Each one can
    /// release a list that waits for the commands ahead of it.
    pub fn issuers(&self) -> impl Iterator<Item = UnitId> + '_ {
        let completed = self.completions.iter().map(|(c, _)| c.issuer());
        let raised = self.raised.iter().map(|raised| raised.issuer);
        completed.chain(raised).chain(self.stalled.iter().copied())
    }
}

/// Deterministic priority queue of modeled DMA completions.
///
/// Drains in `(completion_time, sequence)` order. [`DmaQueue::enqueue`]
/// and [`DmaQueue::enqueue_invalid`] assign the sequence from one counter.
#[derive(Debug, Clone)]
pub struct DmaQueue {
    entries: LaneMap<(GuestTicks, u64), QueueEntry>,
    invalid: LaneMap<(GuestTicks, u64), InvalidEntry>,
    next_seq: u64,
}

impl Default for DmaQueue {
    fn default() -> Self {
        Self {
            entries: LaneMap::new(source::DMA_QUEUE, |(_, seq)| seq),
            invalid: LaneMap::new(source::MFC_INVALID_COMMAND, |(_, seq)| seq),
            next_seq: 0,
        }
    }
}

impl DmaQueue {
    /// Construct an empty queue.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of queued commands, invalid ones included.
    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len() + self.invalid.len()
    }

    /// Whether the queue holds no command.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.invalid.is_empty()
    }

    /// Queue `command`, which the MFC refuses, in the SPU command queue of
    /// `issuer`; the queue reaches it at `time`. Returns the assigned
    /// sequence number.
    pub fn enqueue_invalid(
        &mut self,
        time: GuestTicks,
        issuer: UnitId,
        command: InvalidMfcCommand,
    ) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.invalid.insert(
            (time, seq),
            InvalidEntry {
                issuer,
                queue: MfcQueue::Spu,
                command,
                time,
                reach: Reach::Queued,
                ordering: MfcOrdering::of_command_word(command.word),
                holds_slot: true,
                stall_notify: false,
            },
        );
        seq
    }

    /// Whether both queues of `issuer` are suspended on a raised command.
    ///
    /// A translation fault does not suspend them. It holds only the commands
    /// that depend on the faulted one.
    ///
    /// [CBEA p:227 s:15.10] a command error suspends the operations of both MFC command queues.
    pub fn suspended(&self, issuer: UnitId) -> bool {
        self.invalid.values().any(|entry| {
            entry.reach == Reach::Raised
                && entry.issuer == issuer
                && entry.command.error.suspends_queues()
        })
    }

    /// The marks of every translation fault that the queue reached.
    ///
    /// An immediate atomic command waits for no queued command, and none
    /// waits for it.
    /// [CBEA p:65 s:7.8] the getllar, putllc and putlluc commands do not wait for the other commands of the queue and have no tag.
    fn holds(&self) -> Holds {
        let mut holds = Holds::default();
        let mut queues: BTreeMap<(UnitId, bool), BTreeMap<u64, Entry>> = self
            .invalid
            .values()
            .filter(|e| e.awaits_translation() && !e.command.is_immediate())
            .map(|e| ((e.issuer, e.queue == MfcQueue::Proxy), BTreeMap::new()))
            .collect();
        if queues.is_empty() {
            return holds;
        }
        for ((_, seq), e) in self.entries.iter() {
            let r = e.completion.request();
            if let Some(queue) = queues.get_mut(&(r.issuer(), r.queue() == MfcQueue::Proxy)) {
                let entry = Entry {
                    tag: r.tag_id(),
                    ordering: r.ordering(),
                    last: r.holds_slot() || r.stall_notify(),
                    faulted: false,
                    storage_control: false,
                    command_error: false,
                };
                queue.insert(seq, entry);
            }
        }
        for ((_, seq), e) in self.invalid.iter() {
            if e.command.is_immediate() {
                continue;
            }
            if let Some(queue) = queues.get_mut(&(e.issuer, e.queue == MfcQueue::Proxy)) {
                let entry = Entry {
                    tag: e.tag_id(),
                    ordering: e.ordering,
                    last: e.holds_slot || e.stall_notify,
                    faulted: e.awaits_translation(),
                    storage_control: e.command.is_storage_control(),
                    command_error: !e.command.error.is_translation_exception(),
                };
                queue.insert(seq, entry);
            }
        }
        for entries in queues.values() {
            holds.mark(entries);
        }
        holds
    }

    /// Whether the MFC of `issuer` has a translation fault outstanding.
    ///
    /// [CBEA p:226 s:15.9] only one translation fault can be outstanding.
    fn fault_outstanding(&self, issuer: UnitId) -> bool {
        self.invalid.values().any(|entry| {
            entry.reach == Reach::Raised && entry.issuer == issuer && entry.awaits_translation()
        })
    }

    /// The earliest time the queue completes or refuses a command.
    ///
    /// It skips every command of a suspended issuer, and every command that
    /// waits behind a translation fault.
    pub fn next_event_time(&self) -> Option<GuestTicks> {
        let held = self.holds().held;
        let transfer = self
            .entries
            .iter()
            .find(|((_, seq), e)| !held.contains(seq) && !self.suspended(e.completion.issuer()))
            .map(|((time, _), _)| time);
        let invalid = self
            .invalid
            .iter()
            .find(|((_, seq), e)| {
                e.reach == Reach::Queued && !held.contains(seq) && !self.suspended(e.issuer)
            })
            .map(|((time, _), _)| time);
        match (transfer, invalid) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Enqueue `completion` with optional inline `payload`, returning
    /// the assigned sequence number.
    ///
    /// When `payload` is `Some`, the commit pipeline uses those bytes
    /// at completion time instead of reading from the source address.
    pub fn enqueue(&mut self, completion: DmaCompletion, payload: Option<Vec<u8>>) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.entries.insert(
            (completion.completion_time(), seq),
            QueueEntry {
                completion,
                payload,
            },
        );
        seq
    }

    /// The earliest completion time that fence and barrier ordering allows `request`.
    ///
    /// The floor is the latest completion time of these queued commands
    /// of the same issuer and the same [`MfcQueue`]:
    ///
    /// - a fence or a tag barrier: every command of its tag group
    /// - the barrier command: every command
    /// - behind a queued tag barrier of its group: every command of the
    ///   group that precedes that barrier
    /// - behind a queued barrier command: that barrier command and every
    ///   command that precedes it
    ///
    /// A refused command counts as a queued one, unless it is an immediate
    /// atomic command, which has no order against the others. A completed
    /// command left the queue at or before the present, so it sets no floor.
    ///
    /// [CBE-Handbook p:514 s:19.2.5.2] the MFC checks the tag-group dependencies of its two queues separately.
    pub fn ordering_floor(&self, request: &DmaRequest) -> GuestTicks {
        let (issuer, queue) = (request.issuer(), request.queue());
        let tag = request.tag_id();
        let mine = || {
            let transfers = self
                .entries
                .iter()
                .map(|(key, e)| (key, e.completion.request()))
                .filter(move |(_, r)| r.issuer() == issuer && r.queue() == queue)
                .map(|(key, r)| (key, r.tag_id(), r.ordering()));
            let refused = self
                .invalid
                .iter()
                .filter(move |(_, e)| {
                    e.issuer == issuer && e.queue == queue && !e.command.is_immediate()
                })
                .map(|(key, e)| (key, e.tag_id(), e.ordering));
            transfers.chain(refused)
        };
        let latest = |upto: Option<u64>, same_tag: bool| {
            mine()
                .filter(|((_, seq), group, _)| {
                    upto.is_none_or(|limit| *seq < limit) && (!same_tag || *group == tag)
                })
                .map(|((time, _), _, _)| time)
                .max()
                .unwrap_or(GuestTicks::ZERO)
        };
        let own = match request.ordering() {
            MfcOrdering::None => GuestTicks::ZERO,
            MfcOrdering::Fence | MfcOrdering::TagBarrier => latest(None, true),
            MfcOrdering::QueueBarrier => latest(None, false),
        };
        mine()
            .filter_map(|((_, seq), group, ordering)| match ordering {
                MfcOrdering::TagBarrier if group == tag => Some(latest(Some(seq), true)),
                // Later commands begin when the barrier command itself
                // completes.
                // [CBEA p:72 s:7.9.3] subsequent commands in the queue begin when the barrier command completes.
                MfcOrdering::QueueBarrier => Some(latest(Some(seq + 1), false)),
                _ => None,
            })
            .fold(own, GuestTicks::max)
    }

    /// The earliest completion time of `request` as an element of a list:
    /// the time of the element ahead of it. Zero when `request` starts a
    /// command.
    ///
    /// A command queues its entries together. So `request` is the next
    /// element of a list when the newest entry of its queue is not the last
    /// one of its command. With this floor, the last entry of a list leaves
    /// the queue last, also when that element moves no bytes.
    ///
    /// [CBEA p:59 s:7.4] the elements of a list start and issue in sequence, and have an order among themselves.
    pub fn list_floor(&self, request: &DmaRequest) -> GuestTicks {
        let (issuer, queue) = (request.issuer(), request.queue());
        let transfers = self
            .entries
            .iter()
            .map(|(key, e)| (key, e.completion.request()))
            .filter(|(_, r)| r.issuer() == issuer && r.queue() == queue)
            .map(|(key, r)| (key, r.holds_slot() || r.stall_notify()));
        let refused = self
            .invalid
            .iter()
            .filter(|(_, e)| e.issuer == issuer && e.queue == queue)
            .map(|(key, e)| (key, e.holds_slot || e.stall_notify));
        transfers
            .chain(refused)
            .max_by_key(|((_, seq), _)| *seq)
            .filter(|(_, last)| !last)
            .map_or(GuestTicks::ZERO, |((time, _), _)| time)
    }

    /// The latest completion time of `issuer`'s queued transfers in both
    /// queues of its MFC, or zero when it has none.
    ///
    /// The commit pipeline schedules a command it already knows was
    /// refused no earlier than this tick.
    ///
    /// Facts: `hw.mfc.list_fault.bad_size`, `hw.mfc.list_fault.bad_ea`.
    pub fn issuer_latest_completion(&self, issuer: UnitId) -> GuestTicks {
        self.entries
            .iter()
            .filter(|(_, e)| e.completion.issuer() == issuer)
            .map(|((time, _), _)| time)
            .max()
            .unwrap_or(GuestTicks::ZERO)
    }

    /// For the SPU command queue of one issuer: how many slots its queued
    /// commands hold, and the status bit of every tag group one of them
    /// holds outstanding.
    ///
    /// An invalid command holds a slot and its tag like a transfer does.
    /// A list's elements hold its tag, and one slot between them.
    pub fn issuer_view(&self, issuer: UnitId) -> (u32, u32) {
        self.queue_view(issuer, MfcQueue::Spu)
    }

    /// As [`Self::issuer_view`], for the proxy command queue of `issuer`.
    pub fn proxy_view(&self, issuer: UnitId) -> (u32, u32) {
        self.queue_view(issuer, MfcQueue::Proxy)
    }

    /// Whether neither queue of `issuer` holds a command.
    pub fn issuer_idle(&self, issuer: UnitId) -> bool {
        !self
            .entries
            .values()
            .map(|e| e.completion.issuer())
            .chain(self.invalid.values().map(|e| e.issuer))
            .any(|holder| holder == issuer)
    }

    fn queue_view(&self, issuer: UnitId, queue: MfcQueue) -> (u32, u32) {
        let transfers = self
            .entries
            .values()
            .map(|e| e.completion.request())
            .filter(|r| r.issuer() == issuer && r.queue() == queue)
            .map(|request| {
                let tag = request.tag_id().map_or(0, |tag| tag.status_bit());
                (u32::from(request.holds_slot()), tag)
            });
        let invalid = self
            .invalid
            .values()
            .filter(|e| e.issuer == issuer && e.queue == queue)
            .map(|e| (u32::from(e.holds_slot), e.tag_bit()));
        transfers
            .chain(invalid)
            .fold((0, 0), |(count, tags), (slot, tag)| {
                (count + slot, tags | tag)
            })
    }

    /// For the SPU command queue of one issuer: the status bit of every
    /// tag group with a queued tag barrier, and whether the queue holds a
    /// barrier command.
    ///
    /// A command that faulted on a translation is no barrier here. The queue
    /// reached it, so the commands ahead of it are complete. A faulted
    /// storage control command stays a barrier, because the later commands of
    /// its tag group wait for the command itself.
    ///
    /// See [`DmaQueue::ordering_floor`] for the effect of these barriers.
    pub fn issuer_barriers(&self, issuer: UnitId) -> (u32, bool) {
        let faulted = self.holds().faulted;
        let transfers = self
            .entries
            .iter()
            .map(|((_, seq), e)| (seq, e.completion.request()))
            .filter(|(_, r)| r.issuer() == issuer && r.queue() == MfcQueue::Spu)
            .map(|(seq, r)| (seq, r.tag_id().map_or(0, |t| t.status_bit()), r.ordering()));
        let refused = self
            .invalid
            .iter()
            .filter(|(_, e)| e.issuer == issuer && e.queue == MfcQueue::Spu)
            .map(|((_, seq), e)| (seq, e.tag_bit(), e.ordering));
        transfers
            .chain(refused)
            .filter(|(seq, ..)| !faulted.contains(seq))
            .fold(
                (0, false),
                |(tags, queue), (_, tag, ordering)| match ordering {
                    MfcOrdering::TagBarrier => (tags | tag, queue),
                    MfcOrdering::QueueBarrier => (tags, true),
                    MfcOrdering::None | MfcOrdering::Fence => (tags, queue),
                },
            )
    }

    /// For one issuer: the status bit of every tag group with a queued
    /// list element that carries the stall-and-notify flag.
    ///
    /// A flagged element the queue refused stays in the view: it never
    /// completes, so its list never stalls.
    pub fn stall_notify_tags(&self, issuer: UnitId) -> u32 {
        let queued = self
            .entries
            .values()
            .map(|e| e.completion.request())
            .filter(|r| r.issuer() == issuer && r.stall_notify())
            .fold(0, |tags, r| {
                tags | r.tag_id().map_or(0, |tag| tag.status_bit())
            });
        let refused = self
            .invalid
            .values()
            .filter(|e| e.issuer == issuer && e.stall_notify)
            .fold(0, |tags, e| tags | e.tag_bit());
        queued | refused
    }

    /// Borrow the earliest pending completion without removing it.
    pub fn peek(&self) -> Option<&DmaCompletion> {
        self.entries.values().next().map(|e| &e.completion)
    }

    /// Every pending completion, in the order the queue drains them,
    /// each with whether an inline payload already carries its bytes.
    ///
    /// A payloaded transfer reads no source range at completion.
    pub fn pending(&self) -> impl Iterator<Item = (&DmaCompletion, bool)> + '_ {
        self.entries
            .values()
            .map(|e| (&e.completion, e.payload.is_some()))
    }

    /// Every pending completion with the sequence the queue gave it, in
    /// the order the queue drains them.
    pub fn pending_sequenced(&self) -> impl Iterator<Item = (u64, &DmaCompletion)> + '_ {
        self.entries
            .iter()
            .map(|((_, seq), e)| (seq, &e.completion))
    }

    /// The sequence the queue gives the next command it takes.
    pub fn next_sequence(&self) -> u64 {
        self.next_seq
    }

    /// Remove and return the earliest pending completion.
    pub fn pop_next(&mut self) -> Option<(DmaCompletion, Option<Vec<u8>>)> {
        self.entries
            .pop_first()
            .map(|(_, e)| (e.completion, e.payload))
    }

    /// Drain every completion with `completion_time <= now`, in
    /// `(time, sequence)` order. See [`Self::process_due_translating`] for
    /// the commands that stay queued.
    pub fn pop_due(&mut self, now: GuestTicks) -> Vec<(DmaCompletion, Option<Vec<u8>>)> {
        self.process_due(now).completions
    }

    /// [`Self::process_due_translating`] with every address translating.
    pub fn process_due(&mut self, now: GuestTicks) -> DueCommands {
        self.process_due_translating(now, |_, _| None)
    }

    /// Process everything due by `now`, in `(time, sequence)` order.
    ///
    /// A transfer completes and leaves the queue. A refused command stays
    /// queued, and its error decides what happens:
    ///
    /// - An error that suspends the queues
    ///   ([`MfcCommandError::suspends_queues`]) raises the command. Every
    ///   later command of its issuer stays queued.
    /// - A translation fault raises the command when its MFC has no other
    ///   one outstanding. Otherwise the command stalls and raises nothing.
    ///   Only the commands that depend on it stay queued. A command error
    ///   among them still raises.
    ///
    /// The queue calls `translate` on each transfer it reaches, with a
    /// flag that is `true` when an inline payload carries the bytes.
    /// `translate` returns the fault of an address that does not
    /// translate. The transfer then becomes a refused command, and none of
    /// its bytes move.
    ///
    /// [CBEA p:118 s:9.1.6] after an invalid effective address, the other commands of the queue go on where the fences and barriers permit; the address is checked during the transfer, so a partial transfer may come first.
    pub fn process_due_translating(
        &mut self,
        now: GuestTicks,
        mut translate: impl FnMut(&DmaCompletion, bool) -> Option<MfcCommandError>,
    ) -> DueCommands {
        self.process_reaching(now, None, |c, payloaded| {
            translate(c, payloaded).map_or(TransferReach::Complete, TransferReach::Refuse)
        })
    }

    /// Process every command `issuer` has queued, whatever its time, as
    /// [`Self::process_due_translating`] would once all of them are due.
    /// Every other issuer's commands stay queued.
    pub fn process_issuer_translating(
        &mut self,
        issuer: UnitId,
        mut translate: impl FnMut(&DmaCompletion, bool) -> Option<MfcCommandError>,
    ) -> DueCommands {
        self.process_reaching(GuestTicks::new(u64::MAX), Some(issuer), |c, payloaded| {
            translate(c, payloaded).map_or(TransferReach::Complete, TransferReach::Refuse)
        })
    }

    /// As [`Self::process_due_translating`], with `reach` deciding each
    /// transfer the queue reaches.
    ///
    /// A [`TransferReach::Hold`] ends the drain: the held transfer and
    /// every command after it stay queued as they are.
    pub fn process_due_reaching(
        &mut self,
        now: GuestTicks,
        reach: impl FnMut(&DmaCompletion, bool) -> TransferReach,
    ) -> DueCommands {
        self.process_reaching(now, None, reach)
    }

    /// As [`Self::process_issuer_translating`], with `reach` deciding
    /// each transfer the queue reaches, as in
    /// [`Self::process_due_reaching`].
    pub fn process_issuer_reaching(
        &mut self,
        issuer: UnitId,
        reach: impl FnMut(&DmaCompletion, bool) -> TransferReach,
    ) -> DueCommands {
        self.process_reaching(GuestTicks::new(u64::MAX), Some(issuer), reach)
    }

    fn process_reaching(
        &mut self,
        now: GuestTicks,
        only: Option<UnitId>,
        mut reach: impl FnMut(&DmaCompletion, bool) -> TransferReach,
    ) -> DueCommands {
        let mut due = DueCommands::default();
        let in_scope = |issuer: UnitId| only.is_none_or(|only| only == issuer);
        // Only a refused command changes what waits: a held command never
        // completes, and no held command waits for one that completes.
        let mut held = self.holds().held;
        let mut refused = 0;
        loop {
            let refusals = due.raised.len() + due.stalled.len();
            if refusals != refused {
                refused = refusals;
                held = self.holds().held;
            }
            let runs = |seq: u64, issuer: UnitId| {
                in_scope(issuer) && !held.contains(&seq) && !self.suspended(issuer)
            };
            let transfer = self
                .entries
                .iter()
                .find(|((_, seq), e)| runs(*seq, e.completion.issuer()))
                .map(|(key, _)| key)
                .filter(|(time, _)| *time <= now);
            let invalid = self
                .invalid
                .iter()
                .find(|((_, seq), e)| e.reach == Reach::Queued && runs(*seq, e.issuer))
                .map(|(key, _)| key)
                .filter(|(time, _)| *time <= now);
            let reached = match (transfer, invalid) {
                (None, None) => return due,
                (Some(t), Some(i)) if t < i => self.complete(t, &mut reach, &mut due),
                (Some(t), None) => self.complete(t, &mut reach, &mut due),
                (_, Some(i)) => {
                    self.refuse(i, &mut due);
                    true
                }
            };
            if !reached {
                return due;
            }
        }
    }

    /// Completes or refuses the transfer at `key`, and returns `false`
    /// when `reach` holds it.
    fn complete(
        &mut self,
        key: (GuestTicks, u64),
        reach: &mut impl FnMut(&DmaCompletion, bool) -> TransferReach,
        due: &mut DueCommands,
    ) -> bool {
        let reached = match self.entries.get(key) {
            Some(e) => reach(&e.completion, e.payload.is_some()),
            None => return true,
        };
        let (error, front) = match reached {
            TransferReach::Hold => return false,
            TransferReach::Complete => (None, 0),
            TransferReach::Refuse(error) => (Some(error), 0),
            TransferReach::RefuseAfterFront { error, front } => (Some(error), front),
        };
        let Some(e) = self.entries.remove(key) else {
            return true;
        };
        let Some(error) = error else {
            due.completions.push((e.completion, e.payload));
            return true;
        };
        if let Some(part) = e.completion.request().front(front) {
            // An inline payload is the transfer's length, which the front
            // is shorter than.
            let payload = match &e.payload {
                Some(p) => p.get(..front as usize).map(|p| Some(p.to_vec())),
                None => Some(None),
            };
            if let Some(payload) = payload {
                due.fronts.push((
                    due.completions.len(),
                    DmaCompletion::new(part, e.completion.completion_time()),
                    payload,
                ));
            }
        }
        let command = refused_transfer(&e.completion, e.payload.is_some(), error);
        let issuer = e.completion.issuer();
        let request = e.completion.request();
        self.invalid.insert(
            key,
            InvalidEntry {
                issuer,
                queue: request.queue(),
                command,
                time: key.0,
                reach: Reach::Queued,
                ordering: request.ordering(),
                holds_slot: request.holds_slot(),
                stall_notify: request.stall_notify(),
            },
        );
        self.refuse(key, due);
        true
    }

    /// Raises the refused command at `key`, or stalls it when it is a
    /// second translation fault of its MFC.
    ///
    /// [CBE-Handbook p:117 s:4.3.7.1] after the first outstanding exception, the MFC gets every other translation exception as a miss and stalls the command.
    fn refuse(&mut self, key: (GuestTicks, u64), due: &mut DueCommands) {
        let Some((issuer, command)) = self.invalid.get(key).map(|e| (e.issuer, e.command)) else {
            return;
        };
        let stalls = command.error.is_translation_exception() && self.fault_outstanding(issuer);
        if let Some(mut entry) = self.invalid.get_mut(key) {
            entry.reach = if stalls {
                Reach::Stalled
            } else {
                Reach::Raised
            };
        }
        if stalls {
            due.stalled.push(issuer);
        } else {
            due.raised.push(RaisedMfcCommand { issuer, command });
        }
    }

    /// The queue's partial of the sync-state sum. Each command's sequence
    /// number is its lane object.
    #[inline]
    pub fn sync_partial(&self) -> u128 {
        self.entries.partial().wrapping_add(self.invalid.partial())
    }

    /// [`Self::sync_partial`] computed from every entry.
    pub fn sync_partial_from_scratch(&self) -> u128 {
        self.entries
            .partial_from_scratch()
            .wrapping_add(self.invalid.partial_from_scratch())
    }
}

#[cfg(test)]
#[path = "tests/queue_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/queue_lanes_tests.rs"]
mod lanes_tests;

#[cfg(test)]
#[path = "tests/queue_list_tests.rs"]
mod list_tests;

#[cfg(test)]
#[path = "tests/queue_invalid_tests.rs"]
mod invalid_tests;

#[cfg(test)]
#[path = "tests/queue_hold_tests.rs"]
mod hold_tests;

#[cfg(test)]
#[path = "tests/queue_ordering_tests.rs"]
mod ordering_tests;

#[cfg(test)]
#[path = "tests/queue_issuer_tests.rs"]
mod issuer_tests;

#[cfg(test)]
#[path = "tests/queue_proxy_tests.rs"]
mod proxy_tests;
