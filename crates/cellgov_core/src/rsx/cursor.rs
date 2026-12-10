//! Put / get / reference triple, stop flag and report DMA handle backing
//! the RSX FIFO.
//!
//! Pure-data committed state for the cursor; ring-buffer geometry
//! and drain conditions live in the advance pass.

use cellgov_mem::lanes::{self, source, LaneValue, ObjectLanes};

/// Put / get / reference triple, stop flag and report DMA handle backing
/// the RSX FIFO.
///
/// Invariants (enforced by the advance pass, not here):
///
/// - `put` is only written from the guest-side IO writeback path.
/// - `get` is only written from the advance pass (or savestate
///   restore).
/// - `get <= put` modulo the ring size known to the advance pass.
///
/// Field mutators have no cross-field side effects; the sync-state
/// lanes carry the stored values, with the report DMA handle tagged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RsxFifoCursor {
    put: u32,
    get: u32,
    current_reference: u32,
    methods_stopped: bool,
    report_dma: Option<u32>,
}

impl RsxFifoCursor {
    /// Pristine cursor: all words zero, methods running and no report DMA
    /// handle selected.
    #[inline]
    pub const fn new() -> Self {
        Self {
            put: 0,
            get: 0,
            current_reference: 0,
            methods_stopped: false,
            report_dma: None,
        }
    }

    /// Current put pointer (mirror of the control block's [`super::control_register::PUT_OFFSET`] slot).
    #[inline]
    pub const fn put(self) -> u32 {
        self.put
    }

    /// Current get pointer (mirror of the control block's [`super::control_register::GET_OFFSET`] slot).
    #[inline]
    pub const fn get(self) -> u32 {
        self.get
    }

    /// Current reference value (mirror of the control block's [`super::control_register::REF_OFFSET`] slot).
    #[inline]
    pub const fn current_reference(self) -> u32 {
        self.current_reference
    }

    /// Store a new put value verbatim.
    #[inline]
    pub fn set_put(&mut self, put: u32) {
        self.put = put;
    }

    /// Store a new get value verbatim.
    #[inline]
    pub fn set_get(&mut self, get: u32) {
        self.get = get;
    }

    /// Store a new reference value.
    #[inline]
    pub fn set_reference(&mut self, value: u32) {
        self.current_reference = value;
    }

    /// Whether the channel executes no further method. The advance pass
    /// still moves `get` over each method it skips.
    #[inline]
    pub const fn methods_stopped(self) -> bool {
        self.methods_stopped
    }

    /// Stop method execution on the channel. Nothing in the model starts
    /// it again.
    #[inline]
    pub fn stop_methods(&mut self) {
        self.methods_stopped = true;
    }

    /// The DMA object handle the last `NV4097_SET_CONTEXT_DMA_REPORT`
    /// selected, or `None` before the first select.
    #[inline]
    pub const fn report_dma(self) -> Option<u32> {
        self.report_dma
    }

    /// Store the report DMA object handle verbatim.
    #[inline]
    pub fn set_report_dma(&mut self, handle: u32) {
        self.report_dma = Some(handle);
    }

    /// The cursor's term of the sync-state sum, computed on read.
    pub fn sync_term(&self) -> u128 {
        lanes::value_term(source::RSX_CURSOR, 0, self)
    }
}

/// One lane field per stored value:
///
/// 1. `put`
/// 2. `get`
/// 3. `current_reference`
/// 4. `methods_stopped`
/// 5. `report_dma`: 0 when no handle was selected, else the handle
///    with bit 32 set
impl LaneValue for RsxFifoCursor {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.put));
        lanes.lane(2, 0, u64::from(self.get));
        lanes.lane(3, 0, u64::from(self.current_reference));
        lanes.lane(4, 0, u64::from(self.methods_stopped));
        let report_dma = self.report_dma.map_or(0, |h| (1 << 32) | u64::from(h));
        lanes.lane(5, 0, report_dma);
    }
}

#[cfg(test)]
#[path = "tests/cursor_tests.rs"]
mod tests;
