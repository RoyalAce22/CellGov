//! Find handle fields in CellGov's initialized runtime snapshot and match handle-shaped words across captures.

use std::collections::BTreeSet;
use std::ops::Range;

use cellgov_mem::be::read_u32;
use cellgov_ps3_abi::lv2::kernel_id::{class_of, CLASS_SHIFT, SLOT_SHIFT};
use cellgov_ps3_abi::lv2::process::{
    ProcessObjectClassId, SYS_COND_OBJECT, SYS_EVENT_FLAG_OBJECT, SYS_EVENT_QUEUE_OBJECT,
    SYS_LWCOND_OBJECT, SYS_LWMUTEX_OBJECT, SYS_MUTEX_OBJECT, SYS_RWLOCK_OBJECT,
    SYS_SEMAPHORE_OBJECT,
};

/// Byte offset of the `sleep_queue` field within `sys_lwmutex_t`.
pub const SLEEP_QUEUE_OFFSET: usize = 0x10;

/// Size of `sys_lwmutex_t` in bytes.
pub const SYS_LWMUTEX_T_SIZE: usize = 0x20;

/// Value of `lock_var.owner` in an initialized, unlocked lightweight mutex.
const LWMUTEX_FREE: u32 = 0xffff_ffff;

fn is_valid_lwmutex_attribute(attr: u32) -> bool {
    let recursive = attr & 0xf0;
    let protocol = attr & 0x0f;
    matches!(recursive, 0x10 | 0x20) && matches!(protocol, 1..=4)
}

/// Find four-byte `sleep_queue` fields in initialized, unlocked lightweight mutexes.
///
/// Pass the guest address of `data[0]` as `data_base`. The scan checks four-byte
/// offsets and resumes after each matched structure.
pub fn find_sys_lwmutex_handle_slots(data: &[u8], data_base: u64) -> Vec<Range<u64>> {
    let mut out = Vec::new();
    if data.len() < SYS_LWMUTEX_T_SIZE {
        return out;
    }
    let mut i = 0usize;
    while i + SYS_LWMUTEX_T_SIZE <= data.len() {
        let w0 = read_u32(data, i);
        if w0 == LWMUTEX_FREE {
            let w1 = read_u32(data, i + 0x04);
            let w2 = read_u32(data, i + 0x08);
            let w3 = read_u32(data, i + 0x0c);
            let w4 = read_u32(data, i + 0x10);
            let w5 = read_u32(data, i + 0x14);
            let preamble_match = w1 == 0
                && is_valid_lwmutex_attribute(w2)
                && w3 == 0
                && is_cellgov_kernel_id(w4, SYS_LWMUTEX_OBJECT)
                && w5 == 0;
            if preamble_match {
                let slot_addr = data_base + i as u64 + SLEEP_QUEUE_OFFSET as u64;
                out.push(slot_addr..slot_addr + 4);
                i += SYS_LWMUTEX_T_SIZE;
                continue;
            }
        }
        i += 4;
    }
    out
}

/// Byte offset of the `lwcond_queue` field within `sys_lwcond_t`.
pub const LWCOND_QUEUE_OFFSET: usize = 0x4;

/// Total size of `sys_lwcond_t`.
pub const SYS_LWCOND_T_SIZE: usize = 0x8;

fn is_cellgov_kernel_id(w: u32, class: ProcessObjectClassId) -> bool {
    class_of(w) == class && w & ((1 << SLOT_SHIFT) - 1) == 0
}

/// Find `lwcond_queue` fields for lightweight condition variables with a recognized mutex.
///
/// Pass the result of [`find_sys_lwmutex_handle_slots`] from the same snapshot as `lwmutex_slots`.
///
/// # Panics
///
/// Panics if a slot in `lwmutex_slots` starts below [`SLEEP_QUEUE_OFFSET`].
pub fn find_sys_lwcond_handle_slots(
    data: &[u8],
    data_base: u64,
    lwmutex_slots: &[Range<u64>],
) -> Vec<Range<u64>> {
    let lwmutex_bases: BTreeSet<u64> = lwmutex_slots
        .iter()
        .map(|slot| {
            slot.start
                .checked_sub(SLEEP_QUEUE_OFFSET as u64)
                .unwrap_or_else(|| {
                    panic!("lwmutex handle slot {slot:#x?} starts below its struct base")
                })
        })
        .collect();
    let mut out = Vec::new();
    if lwmutex_bases.is_empty() || data.len() < SYS_LWCOND_T_SIZE {
        return out;
    }
    let mut i = 0usize;
    while i + SYS_LWCOND_T_SIZE <= data.len() {
        let lwmutex_ptr = u64::from(read_u32(data, i));
        if lwmutex_bases.contains(&lwmutex_ptr)
            && is_cellgov_kernel_id(read_u32(data, i + 4), SYS_LWCOND_OBJECT)
        {
            let slot_addr = data_base + i as u64 + LWCOND_QUEUE_OFFSET as u64;
            out.push(slot_addr..slot_addr + 4);
            i += SYS_LWCOND_T_SIZE;
            continue;
        }
        i += 4;
    }
    out
}

/// Which LV2 object a comparison runner's kernel id names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelHandleKind {
    /// `sys_mutex`.
    Mutex,
    /// `sys_cond`.
    Cond,
    /// `sys_rwlock`.
    RwLock,
    /// `sys_event_queue`.
    EventQueue,
    /// `sys_lwmutex` (kernel side of the lightweight mutex).
    LwMutex,
    /// `sys_semaphore`.
    Semaphore,
    /// `sys_lwcond` (kernel side of the lightweight cond).
    LwCond,
    /// `sys_event_flag`.
    EventFlag,
}

/// Classes whose handle windows lie outside guest allocation ranges.
/// Event port and timer handles can overlap heap pointers.
const RUNNER_ID_CLASSES: &[(ProcessObjectClassId, KernelHandleKind)] = &[
    (SYS_MUTEX_OBJECT, KernelHandleKind::Mutex),
    (SYS_COND_OBJECT, KernelHandleKind::Cond),
    (SYS_RWLOCK_OBJECT, KernelHandleKind::RwLock),
    (SYS_EVENT_QUEUE_OBJECT, KernelHandleKind::EventQueue),
    (SYS_LWMUTEX_OBJECT, KernelHandleKind::LwMutex),
    (SYS_SEMAPHORE_OBJECT, KernelHandleKind::Semaphore),
    (SYS_LWCOND_OBJECT, KernelHandleKind::LwCond),
    (SYS_EVENT_FLAG_OBJECT, KernelHandleKind::EventFlag),
];

/// Bits below the class id in a handle the comparison runner minted.
const RUNNER_ID_CLASS_SHIFT: u32 = CLASS_SHIFT;

/// Stride between consecutive ids of one class in that runner's
/// dumps. The bytes under it hold its allocator's reuse counter.
const RUNNER_ID_STEP: u32 = 0x100;

/// Ids that runner's allocator hands out per class.
const RUNNER_ID_COUNT: u32 = 8192;

/// The kind of LV2 object `w` names, when the comparison runner's
/// allocator minted it.
pub fn runner_kernel_handle_kind(w: u32) -> Option<KernelHandleKind> {
    let class = w >> RUNNER_ID_CLASS_SHIFT;
    let (_, kind) = RUNNER_ID_CLASSES.iter().find(|(c, _)| *c == class)?;
    let index = (w & ((1 << RUNNER_ID_CLASS_SHIFT) - 1)) / RUNNER_ID_STEP;
    (index < RUNNER_ID_COUNT).then_some(*kind)
}

/// Identify a shared LV2 class when one word matches the comparison runner's
/// handle shape and the other matches CellGov's, in either order.
pub fn kernel_handle_pair(a: u32, b: u32) -> Option<KernelHandleKind> {
    let pair = |runner: u32, cellgov: u32| {
        let kind = runner_kernel_handle_kind(runner)?;
        is_cellgov_kernel_id(cellgov, class_of(runner)).then_some(kind)
    };
    pair(a, b).or_else(|| pair(b, a))
}

#[cfg(test)]
#[path = "tests/sync_primitive_scan_tests.rs"]
mod tests;
