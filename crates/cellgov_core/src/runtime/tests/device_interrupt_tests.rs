//! The runtime samples the line of each routed interrupt after a committed
//! batch and gives it to the hypervisor's device entry. It takes the
//! interrupts in ascending order of their lowest register file address. A
//! refusal from the entry ends the sample.

use cellgov_lv1::{
    EventReceivePort, InterruptChange, IoIrqBinding, IrqStateBitmapKey, IrqStateBitmapRegistration,
    StateChange,
};
use cellgov_mem::{DmaView, Line, RegisterStore, RegisterWord};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;

use super::*;

#[path = "device_interrupt_kept_line_tests.rs"]
mod kept_line;

#[path = "device_interrupt_parked_source_tests.rs"]
mod parked_source;

#[path = "device_interrupt_refused_event_tests.rs"]
mod refused_event;

#[path = "device_interrupt_running_tests.rs"]
mod running;

#[path = "device_interrupt_returning_tests.rs"]
mod returning;

#[path = "device_timer_tests.rs"]
mod device_timer;

/// The 4.93 row of interrupt 16 gives outlet 30, and the row of interrupt
/// 10 gives outlet 28 (`GAME_OS_IO_IRQ_OUTLETS`).
const INTERRUPT: u64 = 16;
const OUTLET: u64 = 30;
const OTHER_INTERRUPT: u64 = 10;
const OTHER_OUTLET: u64 = 28;

const THREAD_1_PLUG: u8 = 9;
const _: () = assert!(THREAD_1_PLUG as u64 == PLUG);

/// Plug 10 is bit 63 - 10 of status doubleword 0 (`plug_status_bit`).
const OTHER_PLUG: u8 = 10;

const DEVICE: u64 = 0x0100_0000;

/// What the hypervisor refuses for an unknown line on a bound outlet.
const UNKNOWN_LINE: &str =
    "an unknown request line of a device interrupt whose irq outlet is bound";

const HIGH: RegisterWord = RegisterWord { value: 1, known: 1 };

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

/// Declares a register file of one word at each address of `files`, with the
/// line [`bit_0`].
fn declare_files(rt: &mut Runtime, files: &[(u64, RegisterWord)]) {
    rt.memory
        .declare_unmodelled(DEVICE, 0x1000)
        .expect("the device page");
    for &file in files {
        rt.memory
            .declare_registers_with_line(&[file], 0, no_store, None, bit_0)
            .expect("the register file");
    }
}

/// A runtime of [`runtime`] with the `files` of [`declare_files`]. The
/// hypervisor holds thread 1's bitmap, as hypercall 41 leaves it.
fn runtime_with(files: &[(u64, RegisterWord)]) -> Runtime {
    let mut rt = runtime(PLUG_BIT);
    declare_files(&mut rt, files);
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

#[test]
fn a_high_line_raises_its_bound_outlet_and_wakes_the_paused_plug_thread() {
    // Thread 1's mask holds plug 9, so lv1 wakes it
    // [OFW-4.93 lv1 a:0x2C6680-0x2C66DC].
    // Each row gives the words of the files that route to the one
    // interrupt. One high file makes the shared line high, whatever the
    // other file holds.
    let rows: [(&str, &[RegisterWord]); 3] = [
        ("one high file", &[HIGH]),
        ("shared, high then unknown", &[HIGH, RegisterWord::UNKNOWN]),
        ("shared, unknown then high", &[RegisterWord::UNKNOWN, HIGH]),
    ];
    for (row, words) in rows {
        let files: Vec<(u64, RegisterWord)> =
            (DEVICE..).step_by(4).zip(words.iter().copied()).collect();
        let mut rt = runtime_with(&files);
        for &(base, _) in &files {
            rt.route_register_line(base, INTERRUPT);
        }
        bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
        // A negative decrementer ends a mode 0 pause at once, so the thread
        // pauses in mode 1 [OFW-4.93 lv1 a:0x2C6924-0x2C692C].
        let thread_1 = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
        thread_1.borrow_mut().decrementer = 0x8000_0000;
        assert_eq!(run_to_error(&mut rt), StepError::NoRunnableUnit, "{row}");
        let seen = thread_1.borrow();
        assert_eq!(seen.interrupts, 1, "{row}");
        // The wake finds the decrementer negative, so the `hrfid` return
        // from the pause writes DEC = 0 [OFW-4.93 lv1 a:0x102C-0x1050]
        // [OFW-4.93 lv1 a:0x1094-0x109C], at the tick that ends the pause's
        // step.
        assert_eq!(seen.decrementer_writes, vec![(0, 1)], "{row}");
        assert_eq!(
            seen.writes.len(),
            3,
            "{row}: the pause, the take and the finish"
        );
        let after_pause = &seen.writes[1];
        assert_eq!(
            &after_pause[after_pause.len() - 2..],
            &[(11, VECTOR), (12, RAISED_MSR)],
            "{row}"
        );
        assert!(pending(&rt, OUTLET), "{row}");
        assert_eq!(
            rt.hypervisor().groups().interrupt().bitmaps().shadow(key())[0],
            PLUG_BIT,
            "{row}"
        );
        let status = ByteRange::new(GuestAddr::new(BITMAP), 8).expect("the status doubleword");
        let landed = rt.memory.read(status).expect("the status bytes");
        assert_eq!(landed.as_ref(), PLUG_BIT.to_be_bytes(), "{row}");
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
    }
}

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
            what: cellgov_diag::Gap::not_modelled(cellgov_diag::System::Lv1, UNKNOWN_LINE),
        })
    );
    assert!(!pending(&rt, OUTLET));
}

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

#[test]
fn a_low_line_raises_nothing_on_its_bound_outlet() {
    // The poll gives the outlet its event only while the device still
    // requests [OFW-4.93 lv1 a:0x2C0CBC-0x2C0CF4].
    let mut rt = runtime_with(&[(DEVICE, LOW)]);
    rt.route_register_line(DEVICE, INTERRUPT);
    bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
    register(&mut rt, 1, vec![], None);
    run(&mut rt);
    assert_eq!(rt.hypervisor().refusal(), None);
    assert!(!pending(&rt, OUTLET));
}
