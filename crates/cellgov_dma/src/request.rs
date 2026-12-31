//! DMA requests that the latency model times and the commit pipeline applies.

use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::{self, MfcTagId};

/// Direction of a modeled DMA transfer.
///
/// Variant order is part of the determinism contract for any containing
/// type that derives `Ord`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum DmaDirection {
    /// Destination range is globally visible (SPU `put` shape).
    Put = 0,
    /// Source range is globally visible (SPU `get` shape).
    Get = 1,
}

/// How a queued command orders against the other commands of its queue.
///
/// [CBEA p:69 s:7.9] a tag-specific fence orders a command after every preceding command in its tag group; a tag-specific barrier orders the command and every later command of its tag group after every preceding command in the group.
/// [CBEA p:308 s:Appendix D Table D-4] the barrier command orders every preceding nonimmediate command before every following command in the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(u8)]
pub enum MfcOrdering {
    /// No ordering: the command may complete in any order.
    #[default]
    None = 0,
    /// A tag-specific fence.
    Fence = 1,
    /// A tag-specific barrier.
    TagBarrier = 2,
    /// The barrier command, over every command in the queue.
    QueueBarrier = 3,
}

impl MfcOrdering {
    /// The ordering that the MFC command `word` sets in the SPU command
    /// queue. An immediate atomic command and an opcode that this queue
    /// refuses set none.
    ///
    /// The CBE orders `mfcsync`, `mfceieio` and `putqlluc` more strictly than
    /// this model, across tag groups.
    ///
    /// Facts: `hw.mfc.barriers.cbe_sync`, `hw.mfc.barriers.cbe_putqlluc`.
    pub fn of_command_word(word: u32) -> Self {
        match spu::MfcCmd::new(word).opcode() {
            spu::MFC_PUTF | spu::MFC_PUTRF | spu::MFC_GETF | spu::MFC_SNDSIGF => Self::Fence,
            spu::MFC_PUTLF | spu::MFC_PUTRLF | spu::MFC_GETLF => Self::Fence,
            // [CBEA p:68 s:7.8.4] putqlluc creates a tag-specific fence though it has no f modifier.
            spu::MFC_PUTQLLUC => Self::Fence,
            spu::MFC_PUTB | spu::MFC_PUTRB | spu::MFC_GETB | spu::MFC_SNDSIGB => Self::TagBarrier,
            spu::MFC_PUTLB | spu::MFC_PUTRLB | spu::MFC_GETLB => Self::TagBarrier,
            // [CBEA p:62 s:7.7] each storage control command creates a tag-specific barrier.
            spu::MFC_SDCRT | spu::MFC_SDCRTST | spu::MFC_SDCRZ => Self::TagBarrier,
            spu::MFC_SDCRST | spu::MFC_SDCRF => Self::TagBarrier,
            // [CBEA p:71 s:7.9.1] mfcsync creates a tag-specific barrier even though it has no b modifier.
            // [CBEA p:72 s:7.9.2] so does mfceieio.
            spu::MFC_SYNC | spu::MFC_EIEIO => Self::TagBarrier,
            spu::MFC_BARRIER => Self::QueueBarrier,
            _ => Self::None,
        }
    }
}

/// The queue of an MFC that a command came through.
///
/// The two queues have separate slots, tag groups and ordering.
/// [CBEA p:79 s:8.1.3] the tags of the proxy command queue are independent of the tags of the SPU command queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MfcQueue {
    /// The queue that the SPU fills through its channels.
    #[default]
    Spu,
    /// The queue that other processors fill through the problem state
    /// registers of the SPE.
    Proxy,
}

/// An immutable DMA request packet.
///
/// Invariant: `source.length() == destination.length()`. Enforced by
/// [`DmaRequest::new`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DmaRequest {
    direction: DmaDirection,
    source: ByteRange,
    destination: ByteRange,
    issuer: UnitId,
    queue: MfcQueue,
    tag_id: Option<MfcTagId>,
    ordering: MfcOrdering,
    stall_notify: bool,
    holds_slot: bool,
    local_store_source: bool,
    command_word: Option<u32>,
    part_follows: bool,
}

impl DmaRequest {
    /// Construct a `DmaRequest`.
    ///
    /// # Errors
    ///
    /// Returns `None` if `source.length() != destination.length()`. A
    /// zero-length transfer is permitted.
    #[inline]
    pub const fn new(
        direction: DmaDirection,
        source: ByteRange,
        destination: ByteRange,
        issuer: UnitId,
    ) -> Option<Self> {
        if source.length() != destination.length() {
            return None;
        }
        Some(Self {
            direction,
            source,
            destination,
            issuer,
            queue: MfcQueue::Spu,
            tag_id: None,
            ordering: MfcOrdering::None,
            stall_notify: false,
            holds_slot: true,
            local_store_source: false,
            command_word: None,
            part_follows: false,
        })
    }

    /// Mark the transfer as a command of its issuer's proxy queue.
    #[inline]
    pub const fn with_proxy_queue(mut self) -> Self {
        self.queue = MfcQueue::Proxy;
        self
    }

    /// The queue of its issuer's MFC that the command came through.
    #[inline]
    pub const fn queue(self) -> MfcQueue {
        self.queue
    }

    /// Attach the MFC tag-id the SPU issued under. The request holds that
    /// tag group outstanding until it completes.
    #[inline]
    pub const fn with_tag_id(mut self, tag_id: MfcTagId) -> Self {
        self.tag_id = Some(tag_id);
        self
    }

    /// Attach the ordering the command's form sets.
    #[inline]
    pub const fn with_ordering(mut self, ordering: MfcOrdering) -> Self {
        self.ordering = ordering;
        self
    }

    /// The ordering the command's form sets.
    #[inline]
    pub const fn ordering(self) -> MfcOrdering {
        self.ordering
    }

    /// Mark the transfer as a list element with the stall-and-notify flag.
    ///
    /// [CBEA p:129 s:9.3.7] a list element with the stall-and-notify flag stalls its list after the element's transfer completes.
    #[inline]
    pub const fn with_stall_notify(mut self) -> Self {
        self.stall_notify = true;
        self
    }

    /// Whether the transfer is a list element whose list stalls once it
    /// completes.
    #[inline]
    pub const fn stall_notify(self) -> bool {
        self.stall_notify
    }

    /// Mark the transfer as a list element that holds no command-queue
    /// slot: one list command holds one slot, whatever its element count.
    #[inline]
    pub const fn without_slot(mut self) -> Self {
        self.holds_slot = false;
        self
    }

    /// Whether the transfer holds a slot in its issuer's command queue.
    #[inline]
    pub const fn holds_slot(self) -> bool {
        self.holds_slot
    }

    /// Mark a put's source as a range of its issuer's local store, which
    /// the runtime reads when the transfer completes.
    ///
    /// [CBEA p:173 s:10.3] the local-storage access of a queued command is complete when its tag group reads complete.
    #[inline]
    pub const fn with_local_store_source(mut self) -> Self {
        self.local_store_source = true;
        self
    }

    /// Whether the put reads its source from its issuer's local store at
    /// completion.
    #[inline]
    pub const fn local_store_source(self) -> bool {
        self.local_store_source
    }

    /// The range of the issuer's local store the transfer reads or
    /// writes at completion: a get's destination, or the source of a put
    /// from local store.
    #[inline]
    pub const fn local_store_range(self) -> Option<ByteRange> {
        match self.direction {
            DmaDirection::Get => Some(self.destination),
            DmaDirection::Put if self.local_store_source => Some(self.source),
            DmaDirection::Put => None,
        }
    }

    /// Attach the MFC command word the program wrote to issue the
    /// transfer, which a refusal of the transfer reports.
    ///
    /// [CBEA p:113 s:9.1.1] the MFC_Cmd word names the operation the command performs.
    #[inline]
    pub const fn with_command_word(mut self, word: u32) -> Self {
        self.command_word = Some(word);
        self
    }

    /// The MFC command word the program issued; `None` for a transfer no
    /// program command issued.
    #[inline]
    pub const fn command_word(self) -> Option<u32> {
        self.command_word
    }

    /// MFC tag-id the SPU issued under; `None` for PPU/host-initiated DMA.
    #[inline]
    pub const fn tag_id(self) -> Option<MfcTagId> {
        self.tag_id
    }

    /// Direction of the transfer.
    #[inline]
    pub const fn direction(self) -> DmaDirection {
        self.direction
    }

    /// Source range; interpretation depends on [`Self::direction`].
    #[inline]
    pub const fn source(self) -> ByteRange {
        self.source
    }

    /// Destination range; interpretation depends on [`Self::direction`].
    #[inline]
    pub const fn destination(self) -> ByteRange {
        self.destination
    }

    /// The runtime uses this unit ID to route the completion wake event.
    #[inline]
    pub const fn issuer(self) -> UnitId {
        self.issuer
    }

    /// The main-storage range a put writes.
    #[inline]
    pub const fn main_storage_write(self) -> Option<ByteRange> {
        match self.direction {
            DmaDirection::Put => Some(self.destination),
            DmaDirection::Get => None,
        }
    }

    /// The main-storage range the transfer reads: a get's source, or a
    /// put's source when neither an inline payload nor local store holds
    /// its bytes.
    #[inline]
    pub const fn main_storage_read(self, payloaded: bool) -> Option<ByteRange> {
        match self.direction {
            DmaDirection::Get => Some(self.source),
            DmaDirection::Put if payloaded || self.local_store_source => None,
            DmaDirection::Put => Some(self.source),
        }
    }

    /// The transfer with `main` as the main storage that it reads or
    /// writes, for a transfer with one end in main storage. `None` when
    /// `main` has another length.
    #[inline]
    pub const fn with_main_storage(mut self, main: ByteRange) -> Option<Self> {
        if main.length() != self.length() {
            return None;
        }
        match self.direction {
            DmaDirection::Get => self.source = main,
            DmaDirection::Put => self.destination = main,
        }
        Some(self)
    }

    /// Length of the transfer in bytes.
    #[inline]
    pub const fn length(self) -> u64 {
        self.source.length()
    }

    /// The first `len` bytes of the transfer, or `None` when `len` is 0
    /// or not less than the transfer's length.
    ///
    /// The front keeps the issuer, tag, ordering and command word. It
    /// holds no queue slot and asks no stall-and-notify, because the
    /// command does not complete with it.
    pub fn front(self, len: u64) -> Option<Self> {
        if len == 0 || len >= self.length() {
            return None;
        }
        let mut part = self;
        part.source = ByteRange::new(self.source.start(), len)?;
        part.destination = ByteRange::new(self.destination.start(), len)?;
        part.holds_slot = false;
        part.stall_notify = false;
        Some(part)
    }

    /// The transfer as its bus requests, front to back, each with the
    /// count of the transfer's bytes through its end.
    ///
    /// Each part moves up to `line` bytes and keeps the issuer, tag and
    /// command word. Every part except the last ends on a destination
    /// `line` boundary.
    ///
    /// - Only the first part keeps the ordering.
    /// - Only the last part keeps the slot and the stall-and-notify flag.
    ///
    /// A transfer of no bytes has no parts. A `line` of 0 gives no parts.
    ///
    /// A tag barrier on the first part orders later commands of its tag
    /// group after commands that precede the whole transfer.
    /// [CBEA p:69 s:7.9] a tag-specific barrier orders the command and every later command of its tag group after every preceding command in the group.
    pub fn bus_requests(self, line: u64) -> impl Iterator<Item = (u64, Self)> {
        let len = self.length();
        let dst = self.destination.start().raw();
        let mut at = 0u64;
        core::iter::from_fn(move || {
            if at >= len || line == 0 {
                return None;
            }
            let n = (line - dst.wrapping_add(at) % line).min(len - at);
            let part = self.part(at, n)?;
            at += n;
            Some((at, part))
        })
    }

    /// The transfer as one part for each range of `main`, front to back,
    /// with that range as the main storage of the part. `None` when the
    /// ranges do not add up to the transfer's length.
    ///
    /// The parts keep what the parts of [`Self::bus_requests`] keep.
    /// [`Self::part_follows`] is true for each part except the last.
    pub fn placed_in(self, main: &[ByteRange]) -> Option<Vec<Self>> {
        let mut at = 0u64;
        let mut parts = Vec::with_capacity(main.len());
        for &range in main {
            let mut part = self.part(at, range.length())?.with_main_storage(range)?;
            at += range.length();
            part.part_follows = at < self.length();
            parts.push(part);
        }
        (at == self.length()).then_some(parts)
    }

    /// Whether the next request of the issuer is the next part of the same
    /// transfer. The commit queues such requests as one command.
    #[inline]
    pub const fn part_follows(self) -> bool {
        self.part_follows
    }

    /// The request as an entry of the queue, which holds each part by itself.
    #[inline]
    pub const fn as_queue_entry(mut self) -> Self {
        self.part_follows = false;
        self
    }

    /// The transfer whose `parts` [`Self::placed_in`] gave, as if the range of
    /// the first part held all its main storage. `None` without a part, or
    /// when a range ends past the last address.
    pub fn whole_of(parts: &[Self]) -> Option<Self> {
        let (first, last) = (parts.first()?, parts.last()?);
        let len = parts.iter().map(|part| part.length()).sum();
        let mut whole = first.as_queue_entry();
        whole.source = ByteRange::new(first.source.start(), len)?;
        whole.destination = ByteRange::new(first.destination.start(), len)?;
        whole.holds_slot = last.holds_slot;
        whole.stall_notify = last.stall_notify;
        Some(whole)
    }

    /// The `len` bytes of the transfer from its byte `at`, or `None` when
    /// they end after the transfer.
    fn part(self, at: u64, len: u64) -> Option<Self> {
        let end = at.checked_add(len).filter(|&end| end <= self.length())?;
        let last = end == self.length();
        let of = |whole: ByteRange| ByteRange::new(GuestAddr::new(whole.start().raw() + at), len);
        let mut part = self;
        part.source = of(self.source)?;
        part.destination = of(self.destination)?;
        if at > 0 {
            part.ordering = MfcOrdering::None;
        }
        part.holds_slot = self.holds_slot && last;
        part.stall_notify = self.stall_notify && last;
        Some(part)
    }
}

#[cfg(test)]
#[path = "tests/request_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/bus_request_tests.rs"]
mod bus_request_tests;

#[cfg(test)]
#[path = "tests/placed_parts_tests.rs"]
mod placed_parts_tests;

#[cfg(test)]
#[path = "tests/tag_bound_tests.rs"]
mod tag_bound_tests;

#[cfg(test)]
#[path = "tests/request_front_tests.rs"]
mod request_front_tests;
