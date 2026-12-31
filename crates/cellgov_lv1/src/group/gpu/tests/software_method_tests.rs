use super::super::display_event::tests::{block, machine, pause_on, store, OUTLET};
use super::super::storage::tests::{Machine, FIRST_CONTEXT};
use super::*;
use cellgov_effects::Effect;
use cellgov_ps3_abi::lv1::call::GPU_ATTRIBUTE;
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;

/// The bitmap of thread 1. No context has the block of slot 2.
const BITMAP: u64 = 0x1080_0000 + 0xC000 - 0x100;

const KERNEL_MSR: u64 = 0x8000_0000_0000_8032;

/// The tick of each call of a [`Machine`].
const CALL_TICK: u64 = 49_263;

/// Two contexts whose outlets are on plugs of thread 1, which waits in a
/// `pause`. Each cause signals both outlets.
fn two_contexts() -> Machine {
    let mut machine = machine(&[0x820, 0x200]);
    for slot in [0, 1] {
        store(&mut machine, block(slot) + 0x12C0, &[0xFF; 4]);
    }
    pause_on(&mut machine, BITMAP, &[(OUTLET, 9), (OUTLET + 1, 10)]);
    machine
}

/// Runs `method` for the context in slot 1 and commits its writes.
fn run(
    machine: &mut Machine,
    method: u16,
    argument: u32,
) -> Result<DeviceInterruptAnswer, GpuSoftwareMethodError> {
    let method = GpuSoftwareMethod {
        slot: 1,
        method,
        argument,
        unit: UnitId::new(1),
        tick: GuestTicks::new(CALL_TICK),
        time_base: 0,
    };
    let msrs = SavedMsrs([None, Some(KERNEL_MSR)]);
    let running = RunningThreads::default();
    let answer = machine
        .hv
        .run_gpu_method(&method, &machine.mem, &msrs, &running)?;
    for effect in &answer.effects {
        let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
            panic!("not a write: {effect:?}");
        };
        let landed = machine.mem.apply_commit(*range, bytes.bytes());
        landed.expect("the write");
    }
    Ok(answer)
}

#[test]
fn a_flip_method_leaves_the_state_of_its_operation_and_wakes_the_paused_thread() {
    // Facts: `lv1.gpu.flips.method`, `lv1.gpu.flips.method_flip`.
    // Each row: the method, the flip mode of head 1, the operation with its
    // head, and whether it raises a cause. In mode 4, lv1 fails the operation
    // after its work, and the method drops the r3.
    let rows = [
        (0x920, 2, [0x102, 0], true),
        (0x924, 2, [0x102, 1], true),
        (0x924, 4, [0x102, 1], true),
        (0x940, 2, [0x103, 0], false),
        (0x95C, 2, [0x103, 7], false),
    ];
    for (method, mode, [operation, head], raises) in rows {
        let row = format!("{method:#x} mode {mode}");
        let [mut by_method, mut by_call] = [(); 2].map(|()| {
            let mut machine = two_contexts();
            let set = [FIRST_CONTEXT, 0x101, 1, mode];
            assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &set), 0);
            machine
        });
        // Only the method finds a mask that takes the plugs, so the return of
        // the call to thread 1 carries no interrupt.
        store(&mut by_method, BITMAP + IRQ_MASK_OFFSET, &[0xFF; 8]);
        let answer = run(&mut by_method, method, 0x6000).expect("an answer");
        let call = [FIRST_CONTEXT ^ 1, operation, head, 0x6000];
        let r3 = by_call.call(GPU_CONTEXT_ATTRIBUTE, &call);
        assert_eq!(r3 != 0, mode == 4, "{row}");
        assert_eq!(by_method.hv.groups().gpu(), by_call.hv.groups().gpu());
        for slot in [0, 1] {
            let words = |machine: &Machine| machine.words(block(slot) + 0x10B0, 0x90);
            assert_eq!(words(&by_method), words(&by_call), "{row} slot {slot}");
        }
        let threads: Vec<u8> = answer.resumed.iter().map(|to| to.thread).collect();
        assert_eq!(threads, if raises { vec![1] } else { vec![] }, "{row}");
        assert_eq!(answer.interrupted, [], "{row}");
        let status = if raises { 0x0060_0000 } else { 0 };
        assert_eq!(by_method.words(BITMAP, 2), [status, 0], "{row}");
    }
}

#[test]
fn a_method_that_the_model_does_not_answer_changes_no_state() {
    let mut machine = two_contexts();
    assert_eq!(machine.call(GPU_ATTRIBUTE, &[2, 1, 1]), 0);
    let set = [FIRST_CONTEXT, 0x101, 1, 1];
    assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &set), 0);
    let before = machine.hv.groups().clone();
    let call = [FIRST_CONTEXT ^ 1, 0x102, 1, 0];
    let refusal = |machine: &mut Machine| match machine.dispatch(GPU_CONTEXT_ATTRIBUTE, &call) {
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) => what,
        other => panic!("not refused: {other:?}"),
    };
    // The flip check of head 1 is on.
    let checked = run(&mut machine, 0x924, 0).expect_err("a refusal");
    let unknown = run(&mut machine, 0x930, 0).expect_err("a refusal");
    assert_eq!(unknown, NO_FLIP.into());
    assert_eq!(machine.hv.groups(), &before);
    assert_eq!(machine.hv.refusal(), None);
    assert_eq!(checked.what, refusal(&mut machine));
}
