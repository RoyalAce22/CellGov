use cellgov_mem::lanes::{contribution, LaneIndex};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;

use super::*;
use crate::group::gpu::display_event::raise_causes;
use crate::group::interrupt::bitmap::{
    IrqStateBitmapKey, IrqStateBitmapRegistration, IrqStateBitmapState, StatusShadowWrite,
    SHADOW_DOUBLEWORDS,
};
use crate::group::interrupt::raise::unmasked;
use crate::{GpuChange, GpuContext, GpuState};

const WORD: u64 = 0x100;

/// A store of `value` to the bits `written` of [`WORD`], over memory that holds
/// `before`.
fn store(tick: u64, before: u64, written: u64, value: u64) -> MaskStore {
    MaskStore {
        address: WORD,
        before,
        tick: GuestTicks::new(tick),
        written,
        value,
    }
}

#[test]
fn a_reader_gets_the_stores_up_to_its_tick_in_the_order_of_time() {
    // The memory holds 0x11 and then gets the stores in this order. The last
    // two stores share a tick, so they keep their order.
    let stores = [
        store(30, 0x11, 0xFF, 0x33),
        store(10, 0x33, 0xFF00, 0x4433),
        store(20, 0x4433, 0xFFFF, 0x5566),
        store(20, 0x5566, 0xFF, 0x5577),
    ];
    let in_memory = 0x5577;
    // Each row: the tick of the reader, and the value that it gets.
    let rows = [
        (9, 0x11),
        (10, 0x4411),
        (19, 0x4411),
        (20, 0x5577),
        (29, 0x5577),
    ];
    let mut history = MaskHistory::default();
    for kept in stores {
        history.keep(kept);
    }
    for (tick, value) in rows {
        // A reader at its own tick gets the value before guest time reaches it.
        let at = GuestTicks::new(tick);
        assert_eq!(history.value_at(WORD, in_memory, at), value, "tick {tick}");
        history.reach(at);
        assert_eq!(history.value(WORD, in_memory), value, "tick {tick}");
        assert_eq!(history.value(WORD + 8, in_memory), in_memory);
        assert_eq!(history.addresses().collect::<Vec<_>>(), [WORD]);
    }

    history.reach(GuestTicks::new(30));

    assert!(history.is_empty());
    assert_eq!(history.value(WORD, in_memory), in_memory);
    assert_eq!(history.sync_term(), 0);
}

#[test]
fn a_write_at_the_tick_that_guest_time_reached_is_visible_at_once() {
    // Guest time reached 10 while the store of 30 waits. Each row: the tick of
    // the write that then lands, and the value of a reader at 10.
    for (tick, value) in [(10, 0x4411), (11, 0x11)] {
        let mut history = MaskHistory::default();
        history.keep(store(30, 0x11, 0xFF, 0x33));
        history.reach(GuestTicks::new(10));

        history.keep(store(tick, 0x33, 0xFF00, 0x4433));

        assert_eq!(history.value(WORD, 0x4433), value, "tick {tick}");
        history.reach(GuestTicks::new(29));
        assert_eq!(history.value(WORD, 0x4433), 0x4411, "tick {tick}");
        history.reach(GuestTicks::new(30));
        assert!(history.is_empty());
    }
}

#[test]
fn a_thread_tests_the_kept_value_of_each_of_its_mask_doublewords() {
    let key = IrqStateBitmapKey {
        ppe_id: 1,
        thread: 0,
    };
    let lpar_address = 0x200;
    let first = lpar_address + IRQ_MASK_OFFSET;
    // Memory holds the masks after the stores, which cleared each of them.
    let memory = GuestMemory::new(0x1000);
    for index in 0..SHADOW_DOUBLEWORDS as u8 {
        let mut bitmaps = IrqStateBitmapState::default();
        bitmaps.register(IrqStateBitmapRegistration { key, lpar_address });
        bitmaps.write_shadow(StatusShadowWrite {
            key,
            index,
            value: 1,
        });
        assert_eq!(unmasked(&bitmaps, key, &memory), Ok(false), "{index}");
        let address = first + 8 * u64::from(index);
        assert!(bitmaps.mask_doublewords().any(|mask| mask == address));

        bitmaps.keep_mask_store(MaskStore {
            address,
            ..store(30, 1, u64::MAX, 0)
        });

        assert_eq!(unmasked(&bitmaps, key, &memory), Ok(true), "{index}");
    }
}

#[test]
fn the_kept_cause_mask_of_each_context_is_the_one_that_lv1_reads_from_memory() {
    let mut gpu = GpuState::default();
    let mut memory = GuestMemory::new(0);
    crate::install_gpu_memory(&mut memory, "4.93").expect("the GPU's memory");
    for slot in 0..3 {
        let context = GpuContext {
            memory_slot: 0,
            system_mode: 0,
        };
        gpu.apply(GpuChange::ContextAllocated { slot, context });
        let outlet = 20 + u64::from(slot);
        gpu.apply(GpuChange::ContextOutletConstructed { slot, outlet });
    }
    let addresses: Vec<u64> = cause_mask_doublewords(&gpu).collect();
    assert_eq!(addresses.len(), 3);
    for (outlet, &address) in (20..).zip(&addresses) {
        let mask = ByteRange::new(GuestAddr::new(address), 8).expect("a doubleword");
        let open = (1u64 << 33).to_be_bytes();
        memory.apply_commit(mask, &open).expect("the mask");
        let signalled =
            |masks: &MaskHistory| raise_causes(&[1], &gpu, &memory, masks, &mut Vec::new());
        assert_eq!(signalled(&MaskHistory::default()), Ok(vec![outlet]));

        let mut history = MaskHistory::default();
        history.keep(MaskStore {
            address,
            ..store(30, 0, u64::MAX, 1 << 33)
        });
        assert_eq!(signalled(&history), Ok(vec![]), "{outlet}");
        memory.apply_commit(mask, &[0; 8]).expect("the mask");
    }
}

#[test]
fn mask_history_sync_term_lane_vector_golden_in_address_order() {
    let mut history = MaskHistory::default();
    history.keep(MaskStore {
        address: WORD + 8,
        ..store(9, 5, 0xFF, 0x1_0006)
    });
    history.keep(store(8, 3, 0xF0, 0x40));
    history.keep(store(7, 0, 0x0F, 0x02));

    // The bits outside the written bytes are no state.
    let stores = [vec![7, 0x0F, 0x02, 8, 0xF0, 0x40], vec![9, 0xFF, 0x06]];
    let mut sum = 0u128;
    for (object, (reached, stores)) in (0..).zip([3, 5].into_iter().zip(stores)) {
        let mut lane = |field, slot, value| {
            let index = LaneIndex::new(151, object, field, slot);
            sum = sum.wrapping_add(contribution(index, value));
        };
        lane(0, 0, 1);
        lane(1, 0, WORD + 8 * object);
        lane(2, 0, reached);
        for (slot, value) in (0..).zip(stores) {
            lane(3, slot, value);
        }
    }
    assert_eq!(history.sync_term(), sum);
}
