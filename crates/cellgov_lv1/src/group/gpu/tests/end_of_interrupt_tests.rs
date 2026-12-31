use super::super::storage::tests::{own_word, Machine, FIRST_CONTEXT};
use super::tests::{block, close_mask, machine, pause_on, raise, store, OUTLET};
use super::*;
use crate::answer::HypercallDisposition;
use crate::GPU_LV1_AREA_BASE;
use cellgov_ps3_abi::lv1::call::{END_OF_INTERRUPT_EXT, GPU_CONTEXT_INTR};

/// The logical PPE id at 4.93.
const PPE: u64 = 1;

/// The bitmap of thread 1. No context has the block of slot 2.
const BITMAP: u64 = GPU_LV1_AREA_BASE + 0xC000 - 0x100;

/// The end of interrupt of plug 9 or 10 of thread 1.
const PLUG_9: [u64; 3] = [PPE, 1, 9];
const PLUG_10: [u64; 3] = [PPE, 1, 10];

/// A machine with two contexts whose outlets are on plugs 9 and 10 of the
/// running thread 1. A display event left both outlets pending.
fn after_an_event() -> Machine {
    let mut machine = machine(&[0x200, 0x200]);
    pause_on(&mut machine, BITMAP, &[(OUTLET, 9), (OUTLET + 1, 10)]);
    let woken = InterruptChange::ThreadWoken(1);
    machine.hv.apply_change_unchecked(woken.into());
    raise(&mut machine, 0).expect("the event");
    assert_eq!(pending(&machine), [true, true]);
    machine
}

fn pending(machine: &Machine) -> [bool; 2] {
    let ports = machine.hv.groups().interrupt().ports();
    [OUTLET, OUTLET + 1].map(|id| ports.is_pending(id))
}

/// - [OFW-4.93 lv1 a:0x213C64-0x213CA4] tests the words of each context.
#[test]
fn a_context_s_end_of_interrupt_signals_each_context_with_an_unmasked_cause() {
    const ALL: u32 = u32::MAX;
    // Each row: the cause word and the mask of each context, and the outlets
    // that the end of interrupt of plug 9 leaves pending.
    let rows = [
        ([(0, ALL), (0, ALL)], [false, false]),
        ([(2, ALL), (0, ALL)], [true, false]),
        ([(0, ALL), (2, ALL)], [false, true]),
        ([(2, ALL), (0x10, 0x10)], [true, true]),
        ([(2, 0x10), (0x10, 2)], [false, false]),
    ];
    for (words, left) in rows {
        let mut machine = after_an_event();
        for (slot, handle) in [(0, FIRST_CONTEXT), (1, FIRST_CONTEXT ^ 1)] {
            assert_eq!(machine.call(GPU_CONTEXT_INTR, &[handle]), 0);
            assert_eq!(machine.words(block(slot) + 0x12BC, 1), [0]);
        }
        assert_eq!(machine.call(END_OF_INTERRUPT_EXT, &PLUG_10), 0);
        assert_eq!(pending(&machine), [true, false], "{words:x?}");
        for (slot, (causes, mask)) in (0..).zip(words) {
            let bytes = [causes, mask].map(u32::to_be_bytes).concat();
            store(&mut machine, block(slot) + 0x12BC, &bytes);
        }
        assert_eq!(machine.call(END_OF_INTERRUPT_EXT, &PLUG_9), 0);
        assert_eq!(pending(&machine), left, "{words:x?}");
        // Plugs 9 and 10 are bits 54 and 53.
        let bits = u32::from(left[0]) << 22 | u32::from(left[1]) << 21;
        assert_eq!(machine.words(BITMAP, 2), [bits, 0], "{words:x?}");
        // lv1 changes no cause.
        for (slot, (causes, mask)) in (0..).zip(words) {
            let kept = machine.words(block(slot) + 0x12BC, 2);
            assert_eq!(kept, [causes, mask], "{words:x?}");
        }
    }
}

#[test]
fn an_end_of_interrupt_tests_the_cause_mask_from_before_a_later_store() {
    // [OFW-4.93 lv1 a:0x213C64-0x213CA4] reads the mask at the call.
    // Each row: whether the step that stored 0 to the masks ends after the
    // call, and the outlets that the end of interrupt of plug 9 leaves pending.
    for (later, left) in [(false, [false, true]), (true, [true, true])] {
        let mut machine = after_an_event();
        for slot in [0, 1] {
            close_mask(&mut machine, slot, later);
        }

        assert_eq!(machine.call(END_OF_INTERRUPT_EXT, &PLUG_9), 0);

        assert_eq!(pending(&machine), left, "later {later}");
    }
}

#[test]
fn an_end_of_interrupt_whose_gpu_node_the_model_cannot_run_is_a_refusal() {
    const OPEN: &str = "an end of interrupt on an irq outlet of the GPU open, whose node sets a \
                        bit of unknown effect in GPU register 0x88008";
    const OWNED: &str = "a word of a driver info block with a byte whose value a device owns";
    let mut rows = Vec::new();
    // The outlets of the GPU open are 26 and 27.
    for id in [26, 27] {
        let mut machine = machine(&[0x200]);
        pause_on(&mut machine, BITMAP, &[(id, 9)]);
        let event = InterruptChange::EventPending(id);
        machine.hv.apply_change_unchecked(event.into());
        rows.push((machine, OPEN));
    }
    // The cause word of slot 1.
    let mut owned = after_an_event();
    own_word(&mut owned.mem, 0x4000 + 0x12BC);
    rows.push((owned, OWNED));
    for (mut machine, reason) in rows {
        let before = machine.hv.groups().clone();
        let refused = machine.dispatch(END_OF_INTERRUPT_EXT, &PLUG_9);
        let HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) = refused
        else {
            panic!("not refused: {refused:?}");
        };
        assert_eq!(what, reason);
        assert_eq!(machine.hv.groups(), &before, "{reason}");
    }
}
