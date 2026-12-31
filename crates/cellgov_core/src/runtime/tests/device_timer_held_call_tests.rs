//! A call that comes after the end of a device's action, while the clock of
//! another thread is before the end.

use cellgov_ps3_abi::lv1::call::{
    DID_UPDATE_INTERRUPT_MASK, DISCONNECT_IRQ_PLUG_EXT, END_OF_INTERRUPT_EXT,
};

use super::*;

/// The number of the thread that is behind. It has no plug.
const BEHIND: u8 = 2;

#[test]
fn an_interrupt_call_finds_the_end_of_an_action_that_a_lagging_thread_held_back() {
    // Facts: `lv1.interrupt.raise_function.3`.
    //
    // Each row: the call and its r5. lv1 gets the end first:
    // - the registration leaves the bit of the end in the old bitmap, whose
    //   mask lets the end wake the thread;
    // - the disconnect finds a connected plug at the end;
    // - the end of interrupt finds a pending byte;
    // - the mask update finds a thread that the end woke.
    let calls = [
        (CONFIGURE_IRQ_STATE_BITMAP, BITMAP + 0x100),
        (DISCONNECT_IRQ_PLUG_EXT, PLUG),
        (END_OF_INTERRUPT_EXT, PLUG),
        (DID_UPDATE_INTERRUPT_MASK, 0),
    ];
    for (number, r5) in calls {
        let row = format!("call {number}");
        let mut rt = runtime_with_action(end);
        let script = vec![call(SEND_SC, PAUSE, &[1]), Step::Idle(END * 9)];
        let paused = register(&mut rt, 1, script, None);
        // The decrementer is negative, so the return from the pause writes 0
        // to it.
        // Facts: `lv1.dispatch.hrfid_return.decrementer_byte`.
        paused.borrow_mut().decrementer = 0x8000_0000;
        step(&mut rt);
        let args = [number, 1, 1, r5, 0, 0, 0, 0, 0];
        let caller = vec![Step::CallCosting(END, SEND_SC, args)];
        let (caller, _) = spawn(&mut rt, 0, caller, None, KERNEL_MSR, 0);
        let behind = vec![Step::Idle(END / 2), Step::Idle(END * 9)];
        register(&mut rt, BEHIND, behind, None);
        assert_eq!(step(&mut rt), caller, "{row}");
        for _ in 0..STEP_CAP {
            if rt.registry.has_syscall_return(caller) {
                break;
            }
            step(&mut rt);
        }

        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        let answer = rt.registry_mut().drain_syscall_return(caller);
        assert_eq!(answer, Some(0), "{row}");
        let interrupt = rt.hypervisor().groups().interrupt();
        assert_eq!(interrupt.paused().thread(1), None, "{row}");
        let wakes = paused.borrow().decrementer_writes.clone();
        assert_eq!(wakes, vec![(0, END)], "{row}");
        // The disconnect clears the bit. The end of interrupt clears it too,
        // and the outlet's node sets it again while the line is high.
        // Facts: `lv1.interrupt.disconnect_step.5`,
        // `lv1.interrupt.end_of_interrupt_function.9`,
        // `topic:lv1.interrupt.a_device_interrupt_s_node`.
        let status = ByteRange::new(GuestAddr::new(BITMAP), 8).expect("a doubleword");
        let bits = rt.memory.read(status).expect("the old bitmap").to_vec();
        let disconnected = number == DISCONNECT_IRQ_PLUG_EXT;
        let left = if disconnected { 0 } else { PLUG_BIT };
        assert_eq!(bits, left.to_be_bytes(), "{row}");
    }
}
