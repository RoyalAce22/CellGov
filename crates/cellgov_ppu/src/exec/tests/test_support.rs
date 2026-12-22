//! Shared helpers that run PPU instructions for execution tests.

use crate::exec::{execute, ExecuteVerdict};
use crate::instruction::PpuInstruction;
use crate::state::PpuState;
use crate::store_buffer::StoreBuffer;
use cellgov_effects::Effect;
use cellgov_event::UnitId;

/// Stable test-side `UnitId` so the emitted effects' `source` field is
/// predictable across tests.
pub(crate) fn uid() -> UnitId {
    UnitId::new(0)
}

/// Runs one instruction without mapped memory.
///
/// # Panics
///
/// Panics if the instruction stages a store or emits an effect.
pub(crate) fn exec_no_mem(insn: &PpuInstruction, s: &mut PpuState) -> ExecuteVerdict {
    let mut effects = Vec::new();
    let mut store_buf = StoreBuffer::new();
    let v = execute(insn, s, uid(), &[], &mut effects, &mut store_buf);
    assert!(
        store_buf.is_empty(),
        "exec_no_mem: instruction staged {} store-buffer entries; \
         use exec_with_mem instead",
        store_buf.len()
    );
    assert!(
        effects.is_empty(),
        "exec_no_mem: instruction emitted {} effect(s); \
         use exec_with_mem instead",
        effects.len()
    );
    v
}

/// Execute with a single memory region view, then flush the store
/// buffer into `effects` so the caller can inspect the emitted
/// `SharedWriteIntent` packets.
pub(crate) fn exec_with_mem(
    insn: &PpuInstruction,
    s: &mut PpuState,
    base: u64,
    mem: &[u8],
    effects: &mut Vec<Effect>,
) -> ExecuteVerdict {
    let views = [cellgov_mem::RegionView::plain(base, mem)];
    let mut store_buf = StoreBuffer::new();
    let v = execute(insn, s, uid(), &views, effects, &mut store_buf);
    store_buf.flush(effects, uid());
    v
}
