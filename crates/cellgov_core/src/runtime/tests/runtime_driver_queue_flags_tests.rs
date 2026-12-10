//! The commit of a driver-queue method's flag bits into its head slot's
//! word of the driver-info block.

use super::rsx::build_with_sys_rsx_reservation;
use super::*;
use crate::rsx::method::{NV406E_SEMAPHORE_RELEASE, NV406E_SET_REFERENCE, NV_COUNT_SHIFT};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::rsx::GCM_DRIVER_QUEUE;
use cellgov_ps3_abi::lv2::rsx::driver_info;
use cellgov_ps3_abi::lv2::syscall::SYS_RSX_CONTEXT_ALLOCATE;

/// A unit that emits one batch and finishes: a store of each
/// `(address, bytes)` pair, then a driver-queue flag effect for each
/// `(slot, bits)` pair.
#[derive(Clone)]
struct DriverQueueEmitterUnit {
    id: UnitId,
    steps: Cell<u64>,
    stores: Vec<(u64, Vec<u8>)>,
    writes: Vec<(u8, u32)>,
}

impl ExecutionUnit for DriverQueueEmitterUnit {
    type Snapshot = u64;

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        if self.steps.get() >= 1 {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.steps.set(1);
        for (addr, bytes) in &self.stores {
            effects.push(Effect::shared_write(
                ByteRange::new(GuestAddr::new(*addr), bytes.len() as u64).unwrap(),
                cellgov_effects::WritePayload::from_slice(bytes),
                self.id,
                GuestTicks::ZERO,
            ));
        }
        for &(slot, bits) in &self.writes {
            effects.push(Effect::RsxDriverQueueFlags { slot, bits });
        }
        ExecutionStepResult::spent(YieldReason::Finished, budget)
    }

    fn snapshot(&self) -> u64 {
        self.steps.get()
    }
}

fn commit_batch(rt: &mut Runtime, stores: Vec<(u64, Vec<u8>)>, writes: &[(u8, u32)]) {
    let writes = writes.to_vec();
    rt.registry_mut()
        .register_with(|id| DriverQueueEmitterUnit {
            id,
            steps: Cell::new(0),
            stores,
            writes,
        });
    let mut s = rt.step().unwrap();
    rt.commit_step(&mut s).unwrap();
}

fn commit_writes(rt: &mut Runtime, writes: &[(u8, u32)]) {
    commit_batch(rt, Vec::new(), writes);
}

/// Store `words` as a command stream at [`FIFO_BASE`] and move put past
/// them, in one batch.
fn commit_fifo(rt: &mut Runtime, words: &[u32]) {
    use crate::rsx::control_register::PUT_OFFSET;
    let put_slot = rt
        .lv2_host()
        .sys_rsx_context()
        .control_slot(PUT_OFFSET)
        .expect("the context opened a window");
    let put = FIFO_BASE + 4 * words.len() as u32;
    let stream = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    let stores = vec![
        (u64::from(FIFO_BASE), stream),
        (u64::from(put_slot), put.to_be_bytes().to_vec()),
    ];
    commit_batch(rt, stores, &[]);
}

/// The IO offset, and through the identity iomap the address, of the
/// command stream [`commit_fifo`] stores. A new cursor reads from IO
/// offset 0.
const FIFO_BASE: u32 = 0;

fn allocated() -> Runtime {
    let mut rt = build_with_sys_rsx_reservation();
    rt.registry_mut().register_with(|id| Lv2SyscallEmitterUnit {
        id,
        steps: Cell::new(0),
        syscall_args: [
            SYS_RSX_CONTEXT_ALLOCATE,
            0x100,
            0x108,
            0x110,
            0x118,
            0,
            0,
            0,
            0,
        ],
    });
    let mut s = rt.step().unwrap();
    rt.commit_step(&mut s).unwrap();
    assert!(rt.lv2_host().sys_rsx_context().allocated);
    rt
}

fn slot_addr(rt: &Runtime, slot: usize) -> u32 {
    rt.lv2_host().sys_rsx_context().driver_info_addr
        + (driver_info::HEAD_FLIP_FLAGS_OFFSET + slot * driver_info::HEAD_STRIDE) as u32
}

fn slot_word(rt: &Runtime, slot: usize) -> u32 {
    let addr = slot_addr(rt, slot);
    let bytes = rt
        .memory()
        .read(ByteRange::new(GuestAddr::new(u64::from(addr)), 4).unwrap())
        .expect("driver info is backed");
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// An allocated context whose put writes reach the cursor, with an
/// identity iomap over the flat region.
fn fifo_ready() -> Runtime {
    let mut rt = allocated();
    rt.set_rsx_mirror_writes(true);
    rt.lv2_host_mut().seed_rsx_iomap(0, 0, 0x10000);
    rt
}

/// A one-argument method header.
fn hdr(method: u16) -> u32 {
    (1 << NV_COUNT_SHIFT) | u32::from(method)
}

#[test]
fn the_commit_ors_each_slot_bits_into_its_flag_word_and_keeps_the_others() {
    let mut rt = allocated();
    let before: Vec<u32> = (0..driver_info::DRIVER_QUEUE_SLOTS)
        .map(|s| slot_word(&rt, s))
        .collect();
    commit_writes(
        &mut rt,
        &[(1, 0x4000_0001), (7, 0x4000_0020), (1, 0x4000_0004)],
    );
    for (slot, &was) in before.iter().enumerate() {
        let want = match slot {
            1 => was | 0x4000_0005,
            7 => was | 0x4000_0020,
            _ => was,
        };
        assert_eq!(slot_word(&rt, slot), want, "slot {slot}");
    }
}

#[test]
fn a_fifo_driver_queue_method_sets_its_word_in_the_commit_that_lands_the_reference_behind_it() {
    let mut rt = fifo_ready();
    let before = slot_word(&rt, 3);
    commit_fifo(
        &mut rt,
        &[
            hdr(GCM_DRIVER_QUEUE + 4 * 3),
            5,
            hdr(NV406E_SET_REFERENCE),
            0x5E1E_0003,
        ],
    );
    assert_eq!(rt.rsx_cursor().current_reference(), 0x5E1E_0003);
    assert_eq!(slot_word(&rt, 3), before | 0x4000_0020);
    assert!(rt.pending_rsx_effects.is_empty());
}

#[test]
fn a_driver_queue_method_behind_a_label_write_waits_for_it_and_a_later_store_keeps_its_bytes() {
    let mut rt = fifo_ready();
    let before = slot_word(&rt, 3);
    commit_fifo(
        &mut rt,
        &[
            hdr(NV406E_SEMAPHORE_RELEASE),
            0x1111_1111,
            hdr(GCM_DRIVER_QUEUE + 4 * 3),
            13,
            hdr(NV406E_SET_REFERENCE),
            0x5E1E_0003,
        ],
    );
    assert_eq!(rt.rsx_cursor().current_reference(), 0x5E1E_0003);
    assert_eq!(slot_word(&rt, 3), before, "the bits wait behind the label");
    assert_eq!(
        rt.pending_rsx_effects,
        [
            Effect::RsxLabelWrite {
                offset: 0,
                value: 0x1111_1111
            },
            Effect::RsxDriverQueueFlags {
                slot: 3,
                bits: 0x4000_2000
            },
        ]
    );
    // The next batch stores the word's first two bytes. The queued bits
    // come first in that batch, so the store's bytes win. Bit 13 sits in
    // the first byte past the store, which keeps the set bit.
    assert_eq!(before & 0x2000, 0, "bit 13 starts clear");
    let addr = slot_addr(&rt, 3);
    commit_batch(&mut rt, vec![(u64::from(addr), vec![0xAB, 0xCD])], &[]);
    let set = (before | 0x4000_2000).to_be_bytes();
    assert_eq!(
        slot_word(&rt, 3),
        u32::from_be_bytes([0xAB, 0xCD, set[2], set[3]])
    );
    assert!(rt.pending_rsx_effects.is_empty());
}

/// A unit that faults on its first step and emits nothing.
#[derive(Clone)]
struct FaultOnceUnit {
    id: UnitId,
    steps: Cell<u64>,
}

impl ExecutionUnit for FaultOnceUnit {
    type Snapshot = u64;

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        if self.steps.get() >= 1 {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }

    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.steps.set(1);
        ExecutionStepResult {
            yield_reason: YieldReason::Fault,
            consumed_cost: InstructionCost::ZERO,
            local_diagnostics: LocalDiagnostics::empty(),
            fault: Some(cellgov_effects::FaultKind::Guest(0x700)),
            syscall_args: None,
        }
    }

    fn snapshot(&self) -> u64 {
        self.steps.get()
    }
}

#[test]
fn a_driver_queue_method_waits_behind_rsx_work_an_earlier_pass_left_queued() {
    let mut rt = fifo_ready();
    let before = slot_word(&rt, 3);
    // Store the stream and leave put where it is, so this commit walks
    // nothing.
    let words = [hdr(GCM_DRIVER_QUEUE + 4 * 3), 5];
    let stream = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    commit_batch(&mut rt, vec![(u64::from(FIFO_BASE), stream)], &[]);
    // RSX work an earlier pass queued, which a faulted batch does not
    // carry.
    let label = Effect::RsxLabelWrite {
        offset: 0,
        value: 0x1111_1111,
    };
    rt.pending_rsx_effects.push(label.clone());
    rt.rsx_cursor.set_put(FIFO_BASE + 4 * words.len() as u32);
    rt.registry_mut().register_with(|id| FaultOnceUnit {
        id,
        steps: Cell::new(0),
    });
    let mut s = rt.step().unwrap();
    let outcome = rt.commit_step(&mut s).unwrap();
    assert!(outcome.fault_discarded);
    assert_eq!(
        rt.rsx_cursor().get(),
        rt.rsx_cursor().put(),
        "the pass walked"
    );
    assert_eq!(slot_word(&rt, 3), before, "the bits wait behind the label");
    assert_eq!(
        rt.pending_rsx_effects,
        [
            label,
            Effect::RsxDriverQueueFlags {
                slot: 3,
                bits: 0x4000_0020
            },
        ]
    );
}

#[test]
fn a_driver_queue_write_with_no_flag_word_is_dropped_and_named() {
    let past_last = driver_info::DRIVER_QUEUE_SLOTS as u8;
    type Build = fn() -> Runtime;
    let cases: [(&str, Build, u8); 2] = [
        (
            "before the context is allocated",
            build_with_sys_rsx_reservation,
            0,
        ),
        ("slot past the slot count", allocated, past_last),
    ];
    for (what, build, slot) in cases {
        let mut rt = build();
        let site = "dispatch.rsx_driver_queue_flags_unmapped";
        let site_count = |rt: &Runtime| {
            let obs = rt.lv2_host().observability();
            (
                obs.invariant_break_count,
                obs.invariant_break_sites.get(site).copied().unwrap_or(0),
            )
        };
        let (breaks, at_site) = site_count(&rt);
        let word = rt
            .lv2_host()
            .sys_rsx_context()
            .allocated
            .then(|| slot_word(&rt, usize::from(slot)));
        commit_writes(&mut rt, &[(slot, 0x4000_0001)]);
        assert_eq!(site_count(&rt), (breaks + 1, at_site + 1), "{what}");
        if let Some(word) = word {
            assert_eq!(slot_word(&rt, usize::from(slot)), word, "{what}");
        }
    }
}
