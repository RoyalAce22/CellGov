//! The class 2 interrupt of a type 1 SPE that runs a program segment
//! request, through the partition's own calls.

use super::*;
use crate::answer::unmodelled;
use crate::group::interrupt::bitmap::IrqStateBitmapKey;
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::segment_completion::fixture::*;
use crate::group::spe::{InterruptMask, SpeChange, SHADOW_STORAGE_BASE};
use crate::HypercallRefusal;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{
    CLEAR_SPE_INTERRUPT_STATUS, END_OF_INTERRUPT_EXT, GET_SPE_INTERRUPT_STATUS,
    LOGICAL_SPU_GET_MFC_CONTROL,
};
use cellgov_ps3_abi::lv1::end_of_interrupt::END_OF_INTERRUPT_NOT_PENDING_R3;

/// The logical PPE, the thread and the plug of the class 2 outlet.
const OUTLET_PLUG: [u64; 3] = [1, 1, 9];

#[test]
fn an_end_of_interrupt_raises_the_outlet_again_until_the_status_is_clear() {
    // The outlet's node tests the kept status against the mask
    // [OFW-4.93 lv1 a:0x319860-0x319884] [OFW-4.93 lv1 a:0x3198BC-0x3198D0].
    let mut world = World::started(Inverts::default());
    world.step().expect("the start");
    world.call(END_OF_INTERRUPT_EXT, OUTLET_PLUG);
    assert!(world.pending(OUTLET), "the status holds the mailbox bit");
    // The read empties the mailbox, and only the clear takes the bit from
    // the status [OFW-4.93 lv1 a:0x319A54-0x319A94].
    world.call(LOGICAL_SPU_GET_MFC_CONTROL, [SPE, 0x4000, 0]);
    // The raise woke the thread, which pauses again for the next one.
    world.hv.apply_change_unchecked(pause().into());
    // The start gives class 1 the same mask. Its outlet gets no event from
    // the status of class 2.
    let class_1 = OUTLET - 1;
    let outlet = EventReceivePort {
        id: class_1,
        connection: Some(IrqStateBitmapKey {
            ppe_id: 1,
            thread: 1,
        }),
        plug: 11,
    };
    world
        .hv
        .apply_change_unchecked(InterruptChange::OutletPlugConnect(outlet).into());
    world
        .hv
        .apply_change_unchecked(InterruptChange::EventPending(class_1).into());
    world.call(END_OF_INTERRUPT_EXT, [1, 1, 11]);
    assert!(!world.pending(class_1), "class 1 holds no status");
    world.call(END_OF_INTERRUPT_EXT, OUTLET_PLUG);
    assert!(world.pending(OUTLET), "the read alone keeps the status");
    world.call(CLEAR_SPE_INTERRUPT_STATUS, [SPE, 2, 1]);
    world.call(END_OF_INTERRUPT_EXT, OUTLET_PLUG);
    assert!(!world.pending(OUTLET), "the status is clear");

    // An SPE that runs no request holds the status 0. The mask takes each
    // bit, so any bit of a status would raise the outlet.
    let mut idle = World::new(None);
    let mask = InterruptMask {
        spe: SPE,
        class: 2,
        mask: u64::MAX,
    };
    idle.hv
        .apply_change_unchecked(SpeChange::InterruptMaskSet(mask).into());
    idle.hv
        .apply_change_unchecked(InterruptChange::EventPending(OUTLET).into());
    assert_eq!(idle.call(END_OF_INTERRUPT_EXT, OUTLET_PLUG).r3, 0);
    assert!(!idle.pending(OUTLET), "no request runs");
    let again = idle.call(END_OF_INTERRUPT_EXT, OUTLET_PLUG);
    assert_eq!(again.r3, END_OF_INTERRUPT_NOT_PENDING_R3);
}

#[test]
fn a_clear_keeps_the_bits_that_it_does_not_name_and_needs_a_read_mailbox() {
    let mut world = World::started(Inverts::default());
    world.step().expect("the start");
    let load = |world: &World| {
        let load = &world.hv.groups().spe().segments().loads()[&SPE];
        (load.status, load.mailbox)
    };
    // lv1 copies what remains of the status to the shadow page
    // [OFW-4.93 lv1 a:0x319A54-0x319A94], at the doubleword of class 2
    // [OFW-4.93 lv1 a:0x2FC190-0x2FC1A4].
    let copy = |world: &World| world.load(SHADOW_STORAGE_BASE + 0x150, 8);
    world.call(CLEAR_SPE_INTERRUPT_STATUS, [SPE, 2, !1]);
    assert_eq!(load(&world), (1, Some(6)));
    assert_eq!(copy(&world), 1u64.to_be_bytes());
    // lv1 checks the class before it looks up r3, so a running SPE gets the
    // status of a class above 2 too [OFW-4.93 lv1 a:0x2FDFC8]
    // [OFW-4.93 lv1 a:0x2FDFFC] [OFW-4.93 lv1 a:0x2FE194-0x2FE1A4].
    let given = world.call(CLEAR_SPE_INTERRUPT_STATUS, [SPE, 3, 1]);
    assert_eq!(given.r3, 0x2_FFFF_FFEF);
    assert_eq!(load(&world), (1, Some(6)), "class 3");
    for bits in [1, u64::MAX] {
        assert_eq!(
            world.dispatch(CLEAR_SPE_INTERRUPT_STATUS, [SPE, 2, bits]),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: CLEAR_SPE_INTERRUPT_STATUS,
                unit: UnitId::new(1),
                pc: 0x8000_0000_0004_EED8,
                what: unmodelled("an SPE interrupt status clear of the mailbox bit before the partition reads the mailbox word, which sets the bit again"),
            }),
            "bits {bits:#x}"
        );
        assert_eq!(load(&world), (1, Some(6)), "bits {bits:#x}");
    }
    world.call(LOGICAL_SPU_GET_MFC_CONTROL, [SPE, 0x4000, 0]);
    assert_eq!(load(&world), (1, None));
    world.call(CLEAR_SPE_INTERRUPT_STATUS, [SPE, 2, u64::MAX]);
    assert_eq!(load(&world), (0, None));
    assert_eq!(copy(&world), [0; 8]);
}

#[test]
fn an_interrupt_status_call_of_another_class_is_refused_while_the_request_runs() {
    for number in [CLEAR_SPE_INTERRUPT_STATUS, GET_SPE_INTERRUPT_STATUS] {
        for class in [0, 1] {
            let mut world = World::started(Inverts::default());
            assert_eq!(
                world.dispatch(number, [SPE, class, 1]),
                HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                    number,
                    unit: UnitId::new(1),
                    pc: 0x8000_0000_0004_EED8,
                    what: unmodelled(
                        "an interrupt status call of class 0 or 1 on an SPE that runs a request"
                    ),
                }),
                "hypercall {number}, class {class}"
            );
        }
    }
}
