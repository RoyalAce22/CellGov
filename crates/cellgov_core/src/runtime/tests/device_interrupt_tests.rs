//! The runtime samples each routed register file line after a committed
//! batch and gives it to the hypervisor's device entry, in the order of
//! the file's lowest address, and stops at the entry's refusal.

use cellgov_lv1::{
    EventReceivePort, InterruptChange, IoIrqBinding, IrqStateBitmapKey, IrqStateBitmapRegistration,
    StateChange,
};
use cellgov_mem::{DmaView, Line, RegisterStore, RegisterWord};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;

use super::*;

/// The 4.93 row of interrupt 16 gives outlet 30, and the row of interrupt
/// 10 gives outlet 28 (`GAME_OS_IO_IRQ_OUTLETS`).
const INTERRUPT: u64 = 16;
const OUTLET: u64 = 30;
const OTHER_INTERRUPT: u64 = 10;
const OTHER_OUTLET: u64 = 28;

/// Plug 9 of thread 1, whose status bit is [`PLUG_BIT`].
const THREAD_1_PLUG: u8 = 9;
const _: () = assert!(THREAD_1_PLUG as u64 == PLUG);

/// Plug 10 is bit 63 - 10 of status doubleword 0 (`plug_status_bit`).
const OTHER_PLUG: u8 = 10;

/// A device register page past the real memory of [`runtime`].
const DEVICE: u64 = 0x0100_0000;

/// What the hypervisor refuses for an unknown line on a bound outlet.
const UNKNOWN_LINE: &str =
    "an unknown request line of a device interrupt whose irq outlet is bound";

/// A register word whose bit 0 is a known 1.
const HIGH: RegisterWord = RegisterWord { value: 1, known: 1 };

/// A register word whose bit 0 is a known 0.
const LOW: RegisterWord = RegisterWord { value: 0, known: 1 };

/// The rule of a test register file: it refuses every store.
fn no_store(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

/// The line of a test register file: bit 0 of its one word.
fn bit_0(words: &[RegisterWord]) -> Line {
    match words.first() {
        Some(word) if word.known & 1 == 0 => Line::Unknown,
        Some(word) if word.value & 1 == 1 => Line::High,
        Some(_) => Line::Low,
        None => Line::Unknown,
    }
}

fn key() -> IrqStateBitmapKey {
    IrqStateBitmapKey {
        ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
        thread: 1,
    }
}

/// A runtime of [`runtime`] with a register file of one word at each
/// address of `files`, with the line [`bit_0`]. The hypervisor holds
/// thread 1's bitmap, as hypercall 41 leaves it.
fn runtime_with(files: &[(u64, RegisterWord)]) -> Runtime {
    let mut rt = runtime(PLUG_BIT);
    rt.memory
        .declare_unmodelled(DEVICE, 0x1000)
        .expect("the device page");
    for &file in files {
        rt.memory
            .declare_registers_with_line(&[file], 0, no_store, None, bit_0)
            .expect("the register file");
    }
    let bitmap = InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
        key: key(),
        lpar_address: BITMAP,
    });
    rt.hypervisor
        .apply_change_unchecked(StateChange::from(bitmap));
    rt
}

/// Has the hypervisor hold outlet `outlet` bound to `interrupt` and
/// connected to plug `plug` of thread 1, as hypercalls 120 and 33 leave
/// them.
fn bind(rt: &mut Runtime, interrupt: u64, outlet: u64, plug: u8) {
    let changes = [
        InterruptChange::OutletConstructed(EventReceivePort::new(outlet)),
        InterruptChange::OutletBound(IoIrqBinding { interrupt, outlet }),
        InterruptChange::OutletPlugConnect(EventReceivePort {
            id: outlet,
            connection: Some(key()),
            plug,
        }),
    ];
    for change in changes {
        rt.hypervisor
            .apply_change_unchecked(StateChange::from(change));
    }
}

fn pending(rt: &Runtime, outlet: u64) -> bool {
    rt.hypervisor()
        .groups()
        .interrupt()
        .ports()
        .is_pending(outlet)
}

/// The line is high from the start, so the sample after thread 1's
/// `pause` raises outlet 30. Thread 1's mask holds plug 9, so lv1 wakes
/// it [OFW-4.93 lv1 a:0x2C6680-0x2C66DC], and it runs into its interrupt.
/// The event's status write lands in thread 1's bitmap.
#[test]
fn a_high_line_raises_its_bound_outlet_and_wakes_the_paused_plug_thread() {
    let mut rt = runtime_with(&[(DEVICE, HIGH)]);
    rt.route_register_line(DEVICE, INTERRUPT);
    bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
    let thread_1 = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[0])], None);
    run(&mut rt);
    let seen = thread_1.borrow();
    assert_eq!(seen.interrupts, 1);
    assert_eq!(seen.writes.len(), 3, "the pause, the take and the finish");
    let after_pause = &seen.writes[1];
    assert_eq!(
        &after_pause[after_pause.len() - 2..],
        &[(11, VECTOR), (12, RAISED_MSR)]
    );
    assert!(pending(&rt, OUTLET));
    assert_eq!(
        rt.hypervisor().groups().interrupt().bitmaps().shadow(key())[0],
        PLUG_BIT
    );
    let status = ByteRange::new(GuestAddr::new(BITMAP), 8).expect("the status doubleword");
    let landed = rt.memory.read(status).expect("the status bytes");
    assert_eq!(landed.as_ref(), PLUG_BIT.to_be_bytes());
    assert_eq!(rt.hypervisor().refusal(), None);
}

/// An unknown line on a bound outlet whose pending byte is clear is a
/// refusal. The next step stops the run with it, and the outlet stays as
/// it was.
#[test]
fn an_unknown_line_on_a_bound_outlet_stops_the_run_with_the_device_refusal() {
    let mut rt = runtime_with(&[(DEVICE, RegisterWord::UNKNOWN)]);
    rt.route_register_line(DEVICE, INTERRUPT);
    bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
    register(&mut rt, 1, vec![Step::AwaitPause], None);
    assert_eq!(run_to_error(&mut rt), StepError::HypercallRefused);
    assert_eq!(rt.steps_taken(), 1);
    assert_eq!(
        rt.hypervisor().refusal(),
        Some(HypercallRefusal::DeviceInterrupt {
            interrupt: INTERRUPT,
            what: UNKNOWN_LINE,
        })
    );
    assert!(!pending(&rt, OUTLET));
}

/// With no outlet bound, a high line and an unknown line reach no thread
/// and are not a refusal.
#[test]
fn a_line_with_no_bound_outlet_raises_nothing_and_is_not_refused() {
    let words = [HIGH, RegisterWord::UNKNOWN];
    assert_eq!(words.len(), 2);
    for word in words {
        let mut rt = runtime_with(&[(DEVICE, word)]);
        rt.route_register_line(DEVICE, INTERRUPT);
        register(&mut rt, 1, vec![], None);
        run(&mut rt);
        assert_eq!(rt.hypervisor().refusal(), None, "{word:?}");
        assert!(!pending(&rt, OUTLET), "{word:?}");
    }
}

/// A line that the run does not route reaches no interrupt, even when an
/// outlet is bound to the interrupt id. A second file's low line is routed
/// to that id, so the sample is not empty and only the route picks the
/// lines it takes.
#[test]
fn a_line_with_no_route_is_not_sampled() {
    let mut rt = runtime_with(&[(DEVICE, RegisterWord::UNKNOWN), (DEVICE + 4, LOW)]);
    rt.route_register_line(DEVICE + 4, INTERRUPT);
    bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
    register(&mut rt, 1, vec![], None);
    run(&mut rt);
    assert_eq!(rt.hypervisor().refusal(), None);
    assert!(!pending(&rt, OUTLET));
}

/// The sample takes the lines in the order of the file's lowest address,
/// and a refusal ends it. So the lower file's unknown line stops the run
/// before the higher file's high line raises its outlet.
#[test]
fn a_refused_line_ends_the_sample_before_a_line_at_a_higher_address() {
    let mut rt = runtime_with(&[(DEVICE + 4, HIGH), (DEVICE, RegisterWord::UNKNOWN)]);
    rt.route_register_line(DEVICE, INTERRUPT);
    rt.route_register_line(DEVICE + 4, OTHER_INTERRUPT);
    bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
    bind(&mut rt, OTHER_INTERRUPT, OTHER_OUTLET, OTHER_PLUG);
    register(&mut rt, 1, vec![Step::AwaitPause], None);
    assert_eq!(run_to_error(&mut rt), StepError::HypercallRefused);
    assert!(!pending(&rt, OTHER_OUTLET));
}

/// A low line raises nothing on a bound outlet: lv1's poll gives the
/// outlet its event only while the device still requests
/// [OFW-4.93 lv1 a:0x2C0CBC-0x2C0CF4].
#[test]
fn a_low_line_raises_nothing_on_its_bound_outlet() {
    let mut rt = runtime_with(&[(DEVICE, LOW)]);
    rt.route_register_line(DEVICE, INTERRUPT);
    bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
    register(&mut rt, 1, vec![], None);
    run(&mut rt);
    assert_eq!(rt.hypervisor().refusal(), None);
    assert!(!pending(&rt, OUTLET));
}
