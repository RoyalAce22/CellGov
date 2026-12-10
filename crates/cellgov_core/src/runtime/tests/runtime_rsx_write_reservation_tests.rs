//! A memory write that the FIFO advance pass parses lands before the
//! next guest atomic is judged, and clears the reservations that cover it.
//! A write with no backing memory is dropped and named. A flip that the
//! pass parses stays WAITING until the next commit.

use super::driver_queue_flags::{fifo_ready, fifo_stores, hdr, slot_addr, slot_word};
use super::*;
use crate::rsx::method::{NV406E_SEMAPHORE_RELEASE, NV406E_SET_REFERENCE};
use cellgov_effects::WritePayload;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::rsx::GCM_DRIVER_QUEUE;

/// A unit that runs a `lwarx`/`stwcx.` pair on the word at `word`.
///
/// - Step 1 reserves the word's line and stores `stores`, a command
///   stream and its put.
/// - Step 2 stores `value` to the word only while the reservation is
///   still held, as `stwcx.` does, and finishes.
#[derive(Clone)]
pub(super) struct AtomicWordUnit {
    pub(super) id: UnitId,
    pub(super) steps: Cell<u64>,
    pub(super) word: u64,
    pub(super) value: u32,
    pub(super) stores: Vec<(u64, Vec<u8>)>,
}

impl ExecutionUnit for AtomicWordUnit {
    type Snapshot = u64;

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        if self.steps.get() >= 2 {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        let step = self.steps.get();
        self.steps.set(step + 1);
        if step == 0 {
            effects.push(Effect::ReservationAcquire {
                line_addr: self.word,
                source: self.id,
            });
            for (addr, bytes) in &self.stores {
                effects.push(Effect::shared_write(
                    ByteRange::new(GuestAddr::new(*addr), bytes.len() as u64).unwrap(),
                    WritePayload::from_slice(bytes),
                    self.id,
                    GuestTicks::ZERO,
                ));
            }
            return ExecutionStepResult::spent(YieldReason::BudgetExhausted, budget);
        }
        if ctx.reservation_held(self.id) {
            effects.push(Effect::ConditionalStore {
                range: ByteRange::new(GuestAddr::new(self.word), 4).unwrap(),
                bytes: WritePayload::from_slice(&self.value.to_be_bytes()),
                source: self.id,
                source_time: GuestTicks::ZERO,
            });
        }
        ExecutionStepResult::spent(YieldReason::Finished, budget)
    }

    fn snapshot(&self) -> u64 {
        self.steps.get()
    }
}

pub(super) fn read_word(rt: &Runtime, addr: u64) -> u32 {
    let bytes = rt
        .memory()
        .read(ByteRange::new(GuestAddr::new(addr), 4).unwrap())
        .expect("the word is backed");
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

#[test]
fn a_fifo_write_the_pass_parses_fails_a_later_stwcx_on_its_word() {
    /// Which word the guest atomic targets.
    #[derive(Debug, Clone, Copy)]
    enum Target {
        /// Head slot 3's flag word, which a driver-queue method behind a
        /// label write sets.
        DriverQueueSlot3,
        /// The label at offset 0, which a semaphore release writes.
        Label0,
    }
    const LABEL: u32 = 0x1111_1111;
    const GUEST: u32 = 0x0000_0001;
    // A semaphore release, then a driver-queue method on slot 3 with
    // bit 13, then the set reference that ends the walk.
    let words = [
        hdr(NV406E_SEMAPHORE_RELEASE),
        LABEL,
        hdr(GCM_DRIVER_QUEUE + 4 * 3),
        13,
        hdr(NV406E_SET_REFERENCE),
        0x5E1E_0003,
    ];
    for target in [Target::DriverQueueSlot3, Target::Label0] {
        let mut rt = fifo_ready();
        let (word, rsx_value) = match target {
            Target::DriverQueueSlot3 => (
                u64::from(slot_addr(&rt, 3)),
                slot_word(&rt, 3) | 0x4000_2000,
            ),
            Target::Label0 => (
                u64::from(rt.lv2_host().sys_rsx_context().reports_addr),
                LABEL,
            ),
        };
        let stores = fifo_stores(&rt, &words);
        rt.registry_mut().register_with(|id| AtomicWordUnit {
            id,
            steps: Cell::new(0),
            word,
            value: GUEST,
            stores,
        });
        let mut s1 = rt.step().unwrap();
        rt.commit_step(&mut s1).unwrap();
        assert_eq!(
            rt.rsx_cursor().current_reference(),
            0x5E1E_0003,
            "{target:?}: the pass walked the stream"
        );
        let mut s2 = rt.step().unwrap();
        let outcome = rt.commit_step(&mut s2).unwrap();
        // [PPC-Book2 p:10 s:1.7.3.1] a store by another mechanism into
        // the reservation granule loses the reservation, so the stwcx.
        // fails and the RSX's bytes stay.
        assert_eq!(
            outcome.conditional_stores_committed, 0,
            "{target:?}: the stwcx. failed"
        );
        assert_eq!(read_word(&rt, word), rsx_value, "{target:?}");
    }
}

/// The flip pending when a commit begins completes before the pass, so
/// a flip that the pass of that commit parses stays WAITING for the
/// next step to observe.
#[test]
fn a_flip_parsed_while_one_is_pending_stays_waiting_until_the_next_commit() {
    use crate::rsx::flip::CELL_GCM_DISPLAY_FLIP_STATUS_WAITING;
    const FIFO_BASE: u32 = 0x200;
    let mut rt = build_with_rsx_and_label_region(0x4000);
    rt.set_rsx_mirror_writes(true);
    // Each unit stores one 8-byte flip command where the last one ended.
    for (fifo_base, buffer_index) in [(FIFO_BASE, 1), (FIFO_BASE + 8, 2)] {
        rt.registry_mut()
            .register_with(|id| RsxFlipCommandEmitterUnit {
                id,
                steps: Cell::new(0),
                fifo_base,
                buffer_index,
            });
        let mut s = rt.step().unwrap();
        rt.commit_step(&mut s).unwrap();
        assert_eq!(rt.rsx_cursor().get(), fifo_base + 8, "the pass walked");
        assert_eq!(
            rt.rsx_flip().status(),
            CELL_GCM_DISPLAY_FLIP_STATUS_WAITING,
            "flip {buffer_index}"
        );
        assert!(rt.rsx_flip().pending(), "flip {buffer_index}");
        assert_eq!(
            rt.rsx_flip().buffer_index(),
            buffer_index as u8,
            "flip {buffer_index}"
        );
    }
}

/// With no label base the offset is absolute, so a guest can name a
/// label that no region backs. The pass then counts the write, drops
/// it, logs a named invariant break and still consumes the stream.
#[test]
fn an_rsx_label_outside_guest_memory_is_dropped_and_named() {
    const FIFO_BASE: u32 = 0x200;
    // Past the flat region, below the RSX region and the window.
    const UNBACKED: u32 = 0x0002_0000;
    let site = "dispatch.rsx_label_write_failed";
    let mut rt = build_with_rsx_and_label_region(0);
    rt.set_rsx_mirror_writes(true);
    rt.registry_mut()
        .register_with(|id| RsxOffsetReleaseDriverUnit {
            id,
            steps: Cell::new(0),
            fifo_base: FIFO_BASE,
            put_target: FIFO_BASE + 16,
            sem_offset: UNBACKED,
            release_value: 0xCAFE_BABE,
        });
    let mut s1 = rt.step().unwrap();
    rt.commit_step(&mut s1).unwrap();
    assert_eq!(rt.rsx_cursor().get(), FIFO_BASE + 16, "the pass walked");
    assert_eq!(rt.rsx_label_writes_committed(), 1);
    let obs = rt.lv2_host().observability();
    assert_eq!(obs.invariant_break_sites.get(site).copied(), Some(1));
    assert!(rt
        .memory()
        .read(ByteRange::new(GuestAddr::new(u64::from(UNBACKED)), 4).unwrap())
        .is_none());
}
