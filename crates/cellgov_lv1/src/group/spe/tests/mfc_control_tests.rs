use super::*;
use crate::group::spe::segment_completion::fixture::*;
use crate::HypercallRefusal;
use cellgov_event::UnitId;

#[test]
fn the_read_gives_the_mailbox_word_once() {
    // The method keeps the low 32 bits of the register
    // [OFW-4.93 lv1 a:0x2FA01C-0x2FA038].
    let mut world = World::started(Inverts::default());
    world.step().expect("the start");
    let inputs = [SPE, 0x4000, 0];
    let answer = world.call(LOGICAL_SPU_GET_MFC_CONTROL, inputs);
    assert_eq!(answer.r3, 0);
    assert_eq!(answer.outputs(), Some([6, 0, 0, 0, 0, 0, 0]));
    let empty = "an SPE register read of an empty SPU_Out_Intr_Mbox";
    assert_eq!(
        world.dispatch(LOGICAL_SPU_GET_MFC_CONTROL, inputs),
        refused(empty)
    );
}

fn refused(what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: LOGICAL_SPU_GET_MFC_CONTROL,
        unit: UnitId::new(1),
        pc: 0x8000_0000_0004_EED8,
        what,
    })
}

#[test]
fn a_read_that_no_source_answers_is_refused() {
    const NO_REQUEST: &str = "an SPE register read on an id that names no SPE with a program segment request, whose r4 lv1 leaves as a stack value or no source gives";
    let mut running = World::started(Inverts::default());
    running.step().expect("the start");
    let rows = [
        (World::new(None), SPE, 0x4000, NO_REQUEST),
        (running.clone(), OUTLET, 0x4000, NO_REQUEST),
        (
            running.clone(),
            SPE,
            0x3000,
            "an SPE register read of another register than SPU_Out_Intr_Mbox",
        ),
    ];
    for (mut world, spe, offset, what) in rows {
        let given = world.dispatch(LOGICAL_SPU_GET_MFC_CONTROL, [spe, offset, 0]);
        assert_eq!(given, refused(what), "SPE {spe}, offset {offset:#x}");
    }
    running.hv.set_firmware("4.92");
    assert_eq!(
        running.dispatch(LOGICAL_SPU_GET_MFC_CONTROL, [SPE, 0x4000, 0]),
        refused("an SPE register read at a firmware whose lv1 handler is not read")
    );
}
