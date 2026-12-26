use super::super::GpuContext;
use super::*;
use crate::answer::HypercallRefusal;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's GPU interrupt function
/// [OFW-4.93 lv2_kernel a:0x80000000000EB60C].
const KERNEL_SC: u64 = 0x8000_0000_000E_B60C;

/// The handles of the slots 0 to 2 [OFW-4.93 lv1 a:0x214EC8-0x214ED8].
const HANDLES: [u64; 3] = [0x5555_5555, 0x5555_5554, 0x5555_5557];

/// A call whose registers other than r3 hold no zero.
fn request(handle: u64) -> HypercallRequest {
    let mut inputs = [0xDEAD_BEEF; 8];
    inputs[0] = handle;
    HypercallRequest {
        unit: UnitId::new(1),
        number: GPU_CONTEXT_INTR,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(49_263),
        time_base: 0,
    }
}

/// The contexts of the slots 0 and 1 with these causes.
fn contexts(causes: [u32; 2]) -> GpuState {
    let mut state = GpuState::default();
    for (slot, causes) in (0..).zip(causes) {
        let context = GpuContext {
            memory_slot: 0,
            system_mode: 0x200,
        };
        state.apply(GpuChange::ContextAllocated { slot, context });
        state.apply(GpuChange::InterruptCausesSet { slot, causes });
    }
    state
}

fn refusal(what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: GPU_CONTEXT_INTR,
        unit: UnitId::new(1),
        pc: KERNEL_SC,
        what,
    })
}

/// [OFW-4.93 lv1 a:0x212D28-0x212D34] loads the causes and clears them.
#[test]
fn the_dispatch_gives_the_causes_of_a_context_and_clears_them() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let context = GpuContext {
        memory_slot: 0,
        system_mode: 0x200,
    };
    hv.apply_change_unchecked(GpuChange::ContextAllocated { slot: 0, context }.into());
    hv.apply_change_unchecked(
        GpuChange::InterruptCausesSet {
            slot: 0,
            causes: 0x105,
        }
        .into(),
    );
    let HypercallDisposition::Answered(answer) = hv.dispatch(&request(HANDLES[0])) else {
        panic!("not answered");
    };
    assert_eq!(answer.r3, 0);
    assert_eq!(answer.outputs(), Some([0x105, 0, 0, 0, 0, 0, 0]));
    assert_eq!(hv.groups().gpu().controls()[&0].interrupt_causes, 0);
}

/// - [OFW-4.93 lv1 a:0x20CD00-0x20CD08] fails a call with no GPU open.
/// - [OFW-4.93 lv1 a:0x20CE4C-0x20CE50] compares the low word of r3.
/// - [OFW-4.93 lv1 a:0x212D28-0x212D34] loads the causes and clears them.
#[test]
fn a_context_gives_its_causes_once_and_another_handle_gets_illegal_parameter() {
    const REFUSED: u64 = 0xFFFF_FFEF;
    let raised = || contexts([0x105, 0x8000_0002]);
    let cases = [
        ("a free slot", raised(), HANDLES[2], REFUSED, 0, raised()),
        (
            "a high word in r3",
            raised(),
            HANDLES[0] | 0xFFFF_FFFF_0000_0000,
            0,
            0x105,
            contexts([0, 0x8000_0002]),
        ),
        ("a slot number", raised(), 0, REFUSED, 0, raised()),
        (
            "no GPU open",
            GpuState::default(),
            HANDLES[0],
            REFUSED,
            0,
            GpuState::default(),
        ),
        (
            "slot 0",
            raised(),
            HANDLES[0],
            0,
            0x105,
            contexts([0, 0x8000_0002]),
        ),
        (
            "slot 1",
            raised(),
            HANDLES[1],
            0,
            0x8000_0002,
            contexts([0x105, 0]),
        ),
    ];
    for (name, mut state, handle, r3, r4, left) in cases {
        let disposition = take_causes(&request(handle), Some("4.93"), &state);
        let HypercallDisposition::Answered(answer) = disposition else {
            panic!("{name}: not answered: {disposition:?}");
        };
        assert_eq!(answer.r3, r3, "{name}");
        assert_eq!(answer.outputs(), Some([r4, 0, 0, 0, 0, 0, 0]), "{name}");
        for change in answer.changes {
            let crate::StateChange::Gpu(change) = change else {
                panic!("{name}: not a GPU change: {change:?}");
            };
            state.apply(*change);
        }
        assert_eq!(state, left, "{name}");
    }
}

#[test]
fn a_call_that_the_model_does_not_answer_is_refused_by_name() {
    const UNREAD: &str = "a gpu_context_intr at a firmware whose lv1 handler is not read";
    const NONE: &str =
        "a gpu_context_intr of a context with no interrupt cause: lv1 raises causes \
                        for display head interrupts and for other GPU events that CellGov does not \
                        model";
    let cases = [
        (None, contexts([1, 0]), UNREAD),
        (Some("4.92"), contexts([1, 0]), UNREAD),
        (Some("4.93"), contexts([0, 1]), NONE),
    ];
    for (firmware, state, what) in cases {
        assert_eq!(
            take_causes(&request(HANDLES[0]), firmware, &state),
            refusal(what),
            "{firmware:?}"
        );
    }
}
