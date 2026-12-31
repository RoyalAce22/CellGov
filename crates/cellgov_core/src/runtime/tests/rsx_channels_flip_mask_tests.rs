//! The interrupt masks that lv1 reads when it runs a flip method.

use super::*;

/// The plug of [`Gpu::listen`], number 9, in the first mask doubleword.
const PLUG_BIT: u64 = 1 << 54;

/// The cause that a flip method of head 1 raises, 5 plus the head, in the
/// doubleword whose high word is the cause mask.
const FLIP_CAUSE: u64 = 1 << (32 + 5 + 1);

#[test]
fn a_flip_method_tests_each_mask_of_its_own_tick() {
    // Facts: `lv1.gpu.interrupt_causes.cause_5`, `lv1.interrupt.raise_function.4`,
    // `lv1.interrupt.raise_function.5`.
    //
    // The method gets its turn at 1000. Each row: whether the units park, the
    // tick at which the step of the store ends, whether the mask lets the
    // interrupt through before the store, and whether the method wakes the
    // paused thread. If the units park, lv1 runs the method at its turn, in a
    // commit at 510. If not, lv1 runs it at 1100, in a commit at 1200.
    // The store changes the bit that lv1 tests. A store of the method's own
    // tick comes first, as for a display event.
    let rows = [
        (false, 1_050, true, false),
        (false, 1_050, false, true),
        (false, 1_100, true, false),
        (false, 1_100, false, true),
        (false, 1_101, true, true),
        (false, 1_101, false, false),
        (true, 1_000, true, false),
        (true, 1_000, false, true),
        (true, 1_001, true, true),
        (true, 1_001, false, false),
    ];
    let masks = [
        (BITMAP + IRQ_MASK_OFFSET, PLUG_BIT),
        (BLOCKS[0] + 0x12C0, FLIP_CAUSE),
    ];
    for (address, bit) in masks {
        for (parks, stored_at, open, wakes) in rows {
            let row = format!("{address:#x}: parks {parks}, stored at {stored_at}, open {open}");
            let [before, after] = if open { [bit, 0] } else { [0, bit] };
            let mut gpu = Gpu::new();
            let (_, raised) = gpu.listen(u32::MAX, Some(false));
            let behind = gpu.rt.register_unit_with(Idle);
            gpu.commit(&[(address, &before.to_be_bytes())]);
            gpu.clocks(1_000, behind, 500);
            gpu.run(0, &[bind(), method(7, 0x924, &[0])].concat());
            gpu.clocks(stored_at, behind, 500);
            gpu.commit(&[(address, &after.to_be_bytes())]);
            assert!(gpu.rt.gpu.waits_for_lv1(), "{row}");

            if parks {
                let registry = &mut gpu.rt.registry;
                registry.set_clock(behind, GuestTicks::new(510));
                for unit in [UnitId::new(0), behind] {
                    registry.set_status_override(unit, UnitStatus::Blocked);
                }
                gpu.rt.time = GuestTicks::new(510);
            } else {
                gpu.clocks(1_200, behind, 1_100);
            }
            gpu.commit(&[]);

            assert_eq!(gpu.stop(), None, "{row}");
            assert!(!gpu.rt.gpu.waits_for_lv1(), "{row}");
            let expected: &[ExternalRaiser] = if wakes {
                &[ExternalRaiser::Return]
            } else {
                &[]
            };
            assert_eq!(*raised.borrow(), expected, "{row}");
            let interrupt = gpu.rt.hypervisor.groups().interrupt();
            assert_eq!(interrupt.paused().thread(1).is_none(), wakes, "{row}");
        }
    }
}
