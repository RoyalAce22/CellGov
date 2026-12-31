//! The flips that a channel queues with the methods of lv1's own object.

use std::cell::RefCell;
use std::rc::Rc;

use cellgov_exec::{BoundaryRegisters, ChannelStall, ExternalRaiser, StallWake};
use cellgov_lv1::{
    EventReceivePort, GpuSoftwareMethodError, HypercallRefusal, InterruptChange, IrqStateBitmapKey,
    IrqStateBitmapRegistration, PausedThread, SpeChange, SpeRequest,
};
use cellgov_ps3_abi::hw::spu::SPU_RD_EVENT_STAT;
use cellgov_ps3_abi::lv1::call::GPU_ATTRIBUTE;
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_sync::ReservedLine;

use super::*;
use crate::runtime::types::RuntimeMode;
use crate::timer_queue::TimerWakeKind;

#[path = "rsx_channels_flip_mask_tests.rs"]
mod mask;

/// The driver info block of each context.
const BLOCKS: [u64; 2] = [0x1080_0000, 0x1080_4000];

/// The flip status word of head 1 in a driver info block.
const STATUS: u64 = 0x1100;

/// The words that lv1 records for a completed flip of head 1.
const RECORD: u64 = 0x1104;

const PENDING: u32 = 0x4000_0000;
const DONE: u32 = 0x8000_0000;

/// 1419 time base ticks for each of two lines, with 40 guest ticks each.
const TIMER_TICKS: u64 = 2 * 1419 * 40;

/// The guest ticks from one display event to the next.
const PERIOD: u64 = 1_331_330 * 40;

/// Binds lv1's own object to subchannel 7.
fn bind() -> Vec<u32> {
    method(7, 0, &[0xCAFE_BABE])
}

impl Gpu {
    fn flip_mode(&mut self, mode: u64) {
        self.hypercall(GPU_CONTEXT_ATTRIBUTE, &[CONTEXTS[0], 0x101, 1, mode]);
    }

    fn status(&self) -> [u32; 2] {
        BLOCKS.map(|block| self.word(block + STATUS))
    }

    /// The end of the next flip timer.
    fn timer(&self) -> Option<u64> {
        self.rt.next_flip_timer().map(GuestTicks::raw)
    }

    /// Moves the runtime and its first unit to `now`, and `behind` to `clock`.
    fn clocks(&mut self, now: u64, behind: UnitId, clock: u64) {
        self.rt.time = GuestTicks::new(now);
        self.rt.registry.set_clock(UnitId::new(0), self.rt.time);
        self.rt.registry.set_clock(behind, GuestTicks::new(clock));
    }
}

#[test]
fn a_queued_frame_completes_at_the_display_event_which_clears_the_label_of_its_head() {
    // Facts: `lv1.gpu.flips.completion`, `lv1.gpu.flips.label`.
    let mut gpu = Gpu::new();
    let size = 16 << 32 | 16;
    let buffer = [CONTEXTS[1], 0x104, 3, size, 64 << 32 | 0x4000];
    gpu.hypercall(GPU_CONTEXT_ATTRIBUTE, &buffer);
    let old = gpu.status();
    let release =
        |label: u32, value| [method(0, 0x64, &[label << 4]), method(0, 0x6C, &[value])].concat();
    let commands = [
        bind(),
        method(0, 0x60, &[0x6661_6661]),
        method(7, 0x944, &[3]),
        release(1, u32::MAX),
        // The queued buffer of the context in slot 1.
        method(7, 0x924, &[0x8000_010F]),
        release(66, 9),
        method(0, 0x50, &[7]),
    ]
    .concat();
    let put = gpu.run(1, &commands);
    assert_eq!((gpu.stop(), gpu.get(1)), (None, put));
    assert_eq!(gpu.reference(1), 7);
    assert_eq!(gpu.status(), [old[0] | PENDING, old[1] | PENDING | 1 << 3]);
    let labels = |gpu: &Gpu| [1, 66].map(|label| gpu.word(LABELS[1] + (label << 4)));
    assert_eq!(labels(&gpu), [u32::MAX, 9], "the frame did not end yet");

    let event = gpu.rt.next_display_event().expect("a running clock");
    gpu.rt.time = event;
    gpu.rt.registry.set_clock(UnitId::new(0), event);
    gpu.commit(&[]);
    assert_eq!(gpu.stop(), None);
    assert_eq!(gpu.status(), [old[0] | DONE, old[1] | DONE | 1 << 3]);
    assert_eq!(labels(&gpu), [0, 9]);
    for block in BLOCKS {
        let record = [0, 4, 8].map(|at| gpu.word(block + RECORD + at));
        assert_eq!(record, [0x4000, 3, CONTEXTS[1] as u32]);
    }
}

#[test]
fn lv1_runs_a_flip_method_when_each_runnable_clock_reached_its_turn() {
    // In flip mode 1, the end of the timer shows the tick of the flip.
    for set_up_while_it_waits in [false, true] {
        let mut gpu = Gpu::new();
        gpu.rt.set_mode(RuntimeMode::FaultDriven);
        gpu.flip_mode(1);
        let behind = gpu.rt.register_unit_with(Idle);
        gpu.commit(&[]);
        gpu.clocks(1_000, behind, 500);
        let flip = [bind(), method(7, 0x924, &[0]), method(0, 0x50, &[7])];
        let put = gpu.run(0, &flip.concat());
        for clock in [500, 999] {
            gpu.clocks(1_200, behind, clock);
            gpu.commit(&[]);
            assert_eq!((gpu.stop(), gpu.get(0)), (None, put), "clock {clock}");
            assert_eq!((gpu.reference(0), gpu.timer()), (0, None), "clock {clock}");
        }
        if set_up_while_it_waits {
            // Facts: `lv1.gpu.channel_objects.setup_cache`.
            gpu.set_up(0, START);
        }
        gpu.clocks(1_200, behind, 1_100);
        gpu.commit(&[]);
        let end = if set_up_while_it_waits {
            (0, None)
        } else {
            (7, Some(1_100 + TIMER_TICKS))
        };
        assert_eq!((gpu.stop(), (gpu.reference(0), gpu.timer())), (None, end));
        assert!(!gpu.rt.gpu.waits_for_lv1());
    }
}

/// A unit that waits for the loss of its reservation on the first line of
/// device 8.
#[derive(Clone)]
struct Waiter(UnitId);

impl Waiter {
    /// Registers the unit with its reservation.
    fn register(gpu: &mut Gpu) -> UnitId {
        let unit = gpu.rt.register_unit_with(Waiter);
        let line = ReservedLine::containing(DEVICE_8);
        gpu.rt.reservations_mut().insert_or_replace(unit, line);
        unit
    }
}

impl ExecutionUnit for Waiter {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.0
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Blocked
    }

    fn channel_stall(&self) -> Option<ChannelStall> {
        Some(ChannelStall {
            channel: SPU_RD_EVENT_STAT,
            wake: StallWake::Event,
        })
    }

    fn local_reservation(&self) -> Option<u64> {
        Some(DEVICE_8)
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        ExecutionStepResult::spent(YieldReason::BudgetExhausted, budget)
    }

    fn snapshot(&self) {}
}

#[test]
fn lv1_runs_a_flip_method_at_its_turn_when_the_unit_behind_parks_before_the_turn() {
    // The unit that queued the flips is at the turn, or it parked there.
    for first_parks in [false, true] {
        let mut gpu = Gpu::new();
        gpu.flip_mode(1);
        let behind = gpu.rt.register_unit_with(Idle);
        let waiter = Waiter::register(&mut gpu);
        gpu.commit(&[]);
        gpu.clocks(1_000, behind, 500);
        let flip = method(7, 0x924, &[0]);
        let commands = [
            bind(),
            flip.clone(),
            flip,
            release(3, 5),
            method(0, 0x50, &[7]),
        ];
        gpu.run(0, &commands.concat());
        assert_eq!((gpu.reference(0), gpu.timer()), (0, None));

        let registry = &mut gpu.rt.registry;
        registry.set_clock(behind, GuestTicks::new(510));
        registry.set_status_override(behind, UnitStatus::Blocked);
        if first_parks {
            registry.set_status_override(UnitId::new(0), UnitStatus::Blocked);
        }
        gpu.rt.time = GuestTicks::new(510);
        gpu.commit(&[]);
        let row = format!("first parks: {first_parks}");
        assert_eq!((gpu.stop(), gpu.reference(0)), (None, 7), "{row}");
        // The second flip sets the timer again.
        assert_eq!(gpu.timer(), Some(1_000 + TIMER_TICKS), "{row}");
        // The release comes after the flips.
        let clock = gpu.rt.registry.clock(waiter);
        assert_eq!(clock.raw(), 1_000, "{row}");
        assert_eq!(gpu.rt.time().raw(), 510, "{row}");
    }
}

#[test]
fn a_flip_method_wakes_no_unit_before_the_release_that_cleared_its_reservation() {
    let mut gpu = Gpu::new();
    let behind = gpu.rt.register_unit_with(Idle);
    let waiter = Waiter::register(&mut gpu);
    gpu.commit(&[]);
    gpu.clocks(1_000, behind, 500);
    gpu.run(1, &[bind(), method(7, 0x924, &[0])].concat());
    assert!(gpu.rt.gpu.waits_for_lv1());
    // The release of the other context comes at 1200, and lv1 then runs the
    // method at 1100.
    gpu.clocks(1_200, behind, 1_100);
    gpu.run(0, &release(3, 5));
    assert_eq!(gpu.stop(), None);
    assert!(!gpu.rt.gpu.waits_for_lv1());
    let status = gpu.rt.registry.effective_status(waiter);
    assert_eq!(status, Some(UnitStatus::Runnable));
    assert_eq!(gpu.rt.registry.clock(waiter).raw(), 1_200);
}

#[test]
fn a_flip_method_waits_for_an_event_that_is_due_at_its_tick() {
    let mut gpu = Gpu::new();
    let event = gpu.rt.next_display_event().expect("a running clock");
    let at = event.raw();
    let behind = gpu.rt.register_unit_with(Idle);
    gpu.commit(&[]);
    // Each row: the lowest runnable clock, the turn, and the tick of lv1. The
    // runtime is past the event, which did not fire.
    let rows = [
        (at - 1, at - 1, Some(at - 1)),
        (at - 1, at, None),
        (at, at - 1, None),
        (at + 1, at - 1, None),
    ];
    for (clock, turn, tick) in rows {
        gpu.clocks(at + 5, behind, clock);
        let settled = gpu.rt.settled_tick(GuestTicks::new(turn));
        assert_eq!(settled.map(GuestTicks::raw), tick, "{clock} {turn}");
    }
}

/// PPE thread 1, with the raiser of each of its direct external exceptions.
#[derive(Clone)]
struct Listener(UnitId, Rc<RefCell<Vec<ExternalRaiser>>>);

impl ExecutionUnit for Listener {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.0
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn ppe_thread(&self) -> Option<u8> {
        Some(1)
    }

    fn system_call_save_restore(&self) -> Option<SaveRestore> {
        let srr1 = 0x8000_0000_0000_8032;
        Some(SaveRestore { srr0: 0, srr1 })
    }

    fn boundary_registers(&self, _: GuestTicks, _: u64) -> Option<BoundaryRegisters> {
        Some(BoundaryRegisters {
            pc: 0x8000_0000_0000_1000,
            msr: 0x8000_0000_0000_8032,
            dec: 0x1000,
        })
    }

    fn raise_external_exception(&mut self, raiser: ExternalRaiser) -> bool {
        self.1.borrow_mut().push(raiser);
        true
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        ExecutionStepResult::spent(YieldReason::BudgetExhausted, budget)
    }

    fn snapshot(&self) {}
}

/// The interrupt state bitmap of thread 1. No context has the block of
/// slot 2.
const BITMAP: u64 = 0x1080_0000 + 0xC000 - 0x100;

impl Gpu {
    /// Registers a [`Listener`] on the outlet of the first context, whose
    /// cause mask becomes `causes`. With `Some` in `paused`, the thread is in a
    /// `pause`, and the value says whether its decrementer ends it.
    fn listen(
        &mut self,
        causes: u32,
        paused: Option<bool>,
    ) -> (UnitId, Rc<RefCell<Vec<ExternalRaiser>>>) {
        let raised = Rc::new(RefCell::new(Vec::new()));
        let cell = Rc::clone(&raised);
        let unit = self.rt.register_unit_with(|id| Listener(id, cell));
        self.commit(&[]);
        self.store(BLOCKS[0] + 0x12C0, causes);
        self.commit(&[(BITMAP + IRQ_MASK_OFFSET, &[0xFF; 8])]);
        let key = IrqStateBitmapKey {
            ppe_id: game_os_logical_ppe_id("4.93").expect("the logical PPE id"),
            thread: 1,
        };
        let outlet = self.rt.hypervisor.groups().gpu().context_outlets()[&0];
        let mut changes = vec![
            InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
                key,
                lpar_address: BITMAP,
            }),
            InterruptChange::OutletPlugConnect(EventReceivePort {
                id: outlet,
                connection: Some(key),
                plug: 9,
            }),
        ];
        if let Some(decrementer_wakes) = paused {
            changes.push(InterruptChange::ThreadPaused(PausedThread {
                thread: 1,
                decrementer_wakes,
                decrementer_expiry: None,
            }));
            let registry = &mut self.rt.registry;
            registry.set_status_override(unit, UnitStatus::Blocked);
        }
        for change in changes {
            self.rt.hypervisor.apply_change_unchecked(change.into());
        }
        (unit, raised)
    }

    /// Queues `commands` in the first context from a unit that is 10 ticks
    /// past the next display event, and then parks each unit in a commit
    /// before that event. The result is the tick of the event.
    fn park_before_event(&mut self, commands: &[u32]) -> u64 {
        let event = self.rt.next_display_event().expect("a running clock").raw();
        let behind = self.rt.register_unit_with(Idle);
        self.commit(&[]);
        self.clocks(event + 10, behind, event - 20);
        self.run(0, commands);
        for unit in [UnitId::new(0), behind] {
            let registry = &mut self.rt.registry;
            registry.set_status_override(unit, UnitStatus::Blocked);
        }
        self.rt.time = GuestTicks::new(event - 20);
        self.commit(&[]);
        assert_eq!(self.stop(), None);
        assert_eq!(self.rt.registry.lowest_runnable_clock(), None);
        event
    }
}

#[test]
fn a_flip_method_that_waits_for_a_display_event_keeps_the_run_going_to_its_flip() {
    // Facts: `lv1.gpu.flips.completion`.
    let mut gpu = Gpu::new();
    gpu.flip_mode(2);
    // The outlet takes only the cause of a flip of head 1.
    let (_, raised) = gpu.listen(1 << 4, Some(false));
    let event = gpu.park_before_event(&[bind(), method(7, 0x924, &[0])].concat());
    assert!(gpu.rt.gpu.waits_for_lv1());
    gpu.rt.step().expect("the flip wakes the thread");
    assert_eq!(*raised.borrow(), [ExternalRaiser::Return]);
    assert_eq!(gpu.status()[0] & (PENDING | DONE), DONE);
    assert!(gpu.rt.time().raw() > event + 10);
}

/// Binds lv1's own object, and selects the labels of the channel class.
fn bind_and_select_labels() -> Vec<u32> {
    [bind(), method(0, 0x60, &[0x6661_6661])].concat()
}

/// Marks the label of head 1, flips the head, and waits until the end of the
/// flip clears the label.
fn frame() -> Vec<u32> {
    [
        method(0, 0x64, &[1 << 4]),
        method(0, 0x6C, &[u32::MAX]),
        method(7, 0x924, &[0]),
        method(0, 0x68, &[0]),
    ]
    .concat()
}

#[test]
fn a_flip_after_the_flip_of_a_display_event_keeps_the_run_going_to_its_end() {
    // Facts: `lv1.gpu.flips.completion`, `lv1.gpu.flips.label`.
    let mut gpu = Gpu::new();
    let waiter = Waiter::register(&mut gpu);
    gpu.commit(&[]);
    let event = gpu.rt.next_display_event().expect("a running clock");
    let frames = [frame(), frame(), frame(), release(3, 5)].concat();
    gpu.run(0, &[bind_and_select_labels(), frames].concat());
    assert!(!gpu.rt.gpu.waits_for_lv1());
    let registry = &mut gpu.rt.registry;
    registry.set_status_override(UnitId::new(0), UnitStatus::Blocked);
    let step = gpu.rt.step().map(|step| step.unit);
    assert_eq!(step, Ok(waiter), "the release clears the reservation");
    assert_eq!(gpu.word(DEVICE_8 + 0x30), 5);
    // Each of the three flips takes one display event.
    let next = gpu.rt.next_display_event().map(GuestTicks::raw);
    assert_eq!(next, Some(event.raw() + 3 * PERIOD));
}

impl Gpu {
    /// Leaves one runnable unit, at `clock`. The unit of each commit is
    /// parked, and the runtime is at `now`. Returns the runnable unit.
    fn park_behind(&mut self, now: u64, clock: u64) -> UnitId {
        let ahead = self.rt.register_unit_with(Idle);
        self.commit(&[]);
        self.clocks(now, ahead, clock);
        let registry = &mut self.rt.registry;
        registry.set_status_override(UnitId::new(0), UnitStatus::Blocked);
        ahead
    }

    /// Queues a transfer of `issuer` that lands `value` at the real address
    /// `at` at `tick`. The landing wakes a parked issuer.
    fn transfer(&mut self, issuer: UnitId, at: u64, value: u32, tick: u64) {
        let bytes = value.to_be_bytes();
        let (local, main) = (range(0, 4), range(at, 4));
        let put = DmaRequest::new(DmaDirection::Put, local, main, issuer);
        let done = DmaCompletion::new(put.expect("a transfer"), GuestTicks::new(tick));
        self.rt.dma_queue.enqueue(done, Some(bytes.to_vec()));
    }

    /// Takes one step, which must run `unit`, and returns the tick at which it
    /// starts.
    fn step_start(&mut self, unit: UnitId) -> u64 {
        let step = self.rt.step().expect("a runnable unit");
        assert_eq!((self.stop(), step.unit), (None, unit));
        let ran: GuestTicks = step.result.consumed_cost.into();
        step.time_after.raw() - ran.raw()
    }
}

#[test]
fn a_flip_starts_at_the_end_of_the_flip_before_it_when_that_is_after_the_last_commit() {
    // Facts: `lv1.gpu.flips.completion`, `lv1.gpu.flips.label`.
    // Each row: the flip mode, and whether the head has display events. With no
    // display event, the commit of the flips has no event to fire, so the next
    // step fires the end of each timer.
    for (mode, events) in [(2, true), (1, true), (1, false)] {
        let row = format!("mode {mode}, display events {events}");
        let mut gpu = Gpu::new();
        gpu.flip_mode(mode);
        let waiter = Waiter::register(&mut gpu);
        let event = gpu.rt.next_display_event().expect("a running clock").raw();
        if !events {
            gpu.hypercall(GPU_CONTEXT_ATTRIBUTE, &[CONTEXTS[0], 0x108, 1, 4, 1]);
            assert_eq!(gpu.rt.next_event_time(), None, "{row}");
        }
        gpu.park_behind(1_000, event + 10 * PERIOD);
        let frames = [frame(), frame(), frame(), release(3, 5)].concat();
        gpu.run(0, &[bind_and_select_labels(), frames].concat());
        let end = if mode == 2 {
            event + 2 * PERIOD
        } else {
            1_000 + 3 * TIMER_TICKS
        };
        assert_eq!(gpu.step_start(waiter), end, "{row}");
    }
}

#[test]
fn a_command_runs_at_the_tick_of_the_transfer_that_ends_its_wait() {
    // The transfers land in the commit that starts the commands, or at the
    // entry of the next step.
    for in_commit in [true, false] {
        let row = format!("in the commit: {in_commit}");
        let mut gpu = Gpu::new();
        gpu.flip_mode(1);
        let waiter = Waiter::register(&mut gpu);
        let ahead = gpu.park_behind(1_000, 10_000);
        let transfers = |gpu: &mut Gpu| {
            gpu.transfer(ahead, DEVICE_8 + 0x100, 5, 2_000);
            gpu.transfer(ahead, DEVICE_8 + 0x110, 6, 3_000);
        };
        if in_commit {
            transfers(&mut gpu);
        }
        let commands = [
            bind(),
            acquire(16, 5),
            method(7, 0x924, &[0]),
            acquire(17, 6),
            release(3, 5),
        ];
        gpu.run(0, &commands.concat());
        if !in_commit {
            assert_eq!(gpu.timer(), None, "{row}");
            transfers(&mut gpu);
        }
        assert_eq!(gpu.step_start(waiter), 3_000, "{row}");
        assert_eq!(gpu.timer(), Some(2_000 + TIMER_TICKS), "{row}");
    }
}

#[test]
fn a_transfer_to_a_fifo_word_stops_the_run_before_the_events_after_it() {
    let mut gpu = Gpu::new();
    let ahead = gpu.park_behind(1_000, 10_000);
    gpu.transfer(ahead, PUTS[0] + 4, START, 2_000);
    gpu.transfer(ahead, DEVICE_8, 5, 3_000);
    let step = gpu.rt.step().map(|_| ());
    assert_eq!(step, Err(StepError::GpuCommandRefused));
    let (address, length) = (PUTS[0] + 4, 4);
    let stop = gpu.stop().map(|refused| refused.stop);
    assert_eq!(stop, Some(GpuCommandStop::WordStore { address, length }));
    assert_eq!(gpu.word(DEVICE_8), 0);
}

#[test]
fn a_run_ends_as_blocked_when_a_flip_method_waits_and_the_fifo_is_paused() {
    let mut gpu = Gpu::new();
    gpu.rt.set_mode(RuntimeMode::FaultDriven);
    let event = gpu.park_before_event(&[bind(), method(7, 0x924, &[0])].concat());
    gpu.hypercall(GPU_CONTEXT_ATTRIBUTE, &[CONTEXTS[0], 2]);
    assert!(gpu.rt.gpu.waits_for_lv1());
    assert_eq!(gpu.rt.step().map(|_| ()), Err(StepError::AllBlocked));
    assert_eq!(gpu.rt.time().raw(), event);
    assert_eq!(gpu.status()[0] & (PENDING | DONE), 0);
}

#[test]
fn flips_in_a_circle_of_commands_stop_the_run_when_no_unit_can_run() {
    let mut gpu = Gpu::new();
    gpu.rt.set_mode(RuntimeMode::FaultDriven);
    let event = gpu.rt.next_display_event().expect("a running clock").raw();
    let writes: Vec<u32> = (0..120_000).flat_map(|_| method(0, 0x50, &[1])).collect();
    let circle = [bind_and_select_labels(), frame(), writes, jump(START)].concat();
    // PUT is an offset that the FIFO never reaches.
    gpu.place(0, START, &circle);
    gpu.kick(0, START - 4);
    let registry = &mut gpu.rt.registry;
    registry.set_status_override(UnitId::new(0), UnitStatus::Blocked);
    let step = gpu.rt.step().map(|_| ());
    assert_eq!(step, Err(StepError::GpuCommandRefused));
    let stop = gpu.stop().map(|refused| refused.stop);
    assert_eq!(stop, Some(GpuCommandStop::NoEnd));
    // One walk reads one turn of the circle, far below the limit, so the stop
    // counts the walks of several display events.
    assert!(gpu.rt.time().raw() > event + PERIOD);
}

#[test]
fn a_flip_that_can_still_complete_is_left_when_a_decrementer_wakes_a_thread() {
    // The thread waits for the end of a request of an SPE, whose block the
    // kernel can still queue after the flip.
    const PAUSE_FIFO: [u64; 4] = [2, 0, 0, 0];
    const FLIP: [u64; 4] = [0x102, 1, 0, 0];
    // Only head 1 has display events.
    const FLIP_HEAD_0: [u64; 4] = [0x102, 0, 0, 0];
    const EVENTS_OFF: [u64; 4] = [0x108, 1, 4, 1];
    // Each row: whether a flip method waits for lv1, the operations of
    // `gpu_context_attribute` after it, and whether the run goes on.
    let rows: [(bool, &[[u64; 4]], bool); 6] = [
        (false, &[], false),
        (false, &[FLIP], true),
        (false, &[FLIP, EVENTS_OFF], false),
        (false, &[FLIP_HEAD_0], false),
        (true, &[], true),
        (true, &[PAUSE_FIFO], false),
    ];
    for (waits, operations, goes_on) in rows {
        let row = format!("waits {waits}, {operations:x?}");
        let mut gpu = Gpu::new();
        let (unit, _) = gpu.listen(1 << 4, Some(true));
        let request = SpeRequest { spe: 11, block: 0 };
        let change = SpeChange::RequestStarted(request);
        gpu.rt.hypervisor.apply_change_unchecked(change.into());
        let flip = if waits {
            [bind(), method(7, 0x924, &[0])].concat()
        } else {
            bind()
        };
        let event = gpu.park_before_event(&flip);
        assert_eq!(gpu.rt.gpu.waits_for_lv1(), waits, "{row}");
        for operation in operations {
            gpu.hypercall(GPU_CONTEXT_ATTRIBUTE, &[&CONTEXTS[..1], operation].concat());
        }
        let deadline = GuestTicks::new(event - 10);
        let wakes = &mut gpu.rt.timer_wakes;
        let displaced = wakes.insert(deadline, unit, TimerWakeKind::Decrementer);
        assert_eq!(displaced, None);
        let step = gpu.rt.step().map(|_| ());
        let end = if goes_on {
            Ok(())
        } else {
            Err(StepError::HypercallRefused)
        };
        assert_eq!(step, end, "{row}");
        assert!(gpu.rt.time().raw() < event, "{row}");
    }
}

#[test]
fn a_flip_method_wakes_or_interrupts_the_thread_of_the_context_s_outlet() {
    // Facts: `lv1.gpu.interrupt_causes.cause_5`.
    // A paused thread takes the interrupt in the return from its `pause`.
    let rows = [
        (Some(false), ExternalRaiser::Return),
        (None, ExternalRaiser::Handler),
    ];
    for (pause, raiser) in rows {
        let paused = pause.is_some();
        let mut gpu = Gpu::new();
        let (unit, raised) = gpu.listen(u32::MAX, pause);
        // The method waits for the thread that is behind, so lv1 runs it
        // before the time of the commit.
        let behind = gpu.rt.register_unit_with(Idle);
        gpu.commit(&[]);
        // A paused thread starts before the method's tick, so its clock shows
        // the tick at which it goes on.
        let clock = if paused { 500 } else { 1_100 };
        gpu.rt.registry.set_clock(unit, GuestTicks::new(clock));
        gpu.clocks(1_000, behind, 500);
        gpu.run(0, &[bind(), method(7, 0x924, &[0])].concat());
        assert!(raised.borrow().is_empty(), "paused {paused}");
        gpu.clocks(1_200, behind, 1_100);
        gpu.commit(&[]);
        assert_eq!(gpu.stop(), None, "paused {paused}");
        // Plug 9 is bit 54 of the doubleword, and this word is its high half.
        assert_eq!(gpu.word(BITMAP), 1 << 22, "paused {paused}");
        assert_eq!(*raised.borrow(), [raiser], "paused {paused}");
        let groups = gpu.rt.hypervisor.groups();
        assert!(groups.interrupt().paused().thread(1).is_none());
        let status = gpu.rt.registry.effective_status(unit);
        assert_eq!(status, Some(UnitStatus::Runnable), "paused {paused}");
        let clock = gpu.rt.registry.clock(unit);
        assert_eq!(clock.raw(), 1_100, "paused {paused}");
    }
}

#[test]
fn a_flip_method_whose_operation_is_refused_stops_the_run_with_the_reason() {
    // The flip check of head 1 is on, and the flip needs a timer.
    let checked = || {
        let mut gpu = Gpu::new();
        gpu.hypercall(GPU_ATTRIBUTE, &[2, 1, 1]);
        gpu.flip_mode(1);
        gpu
    };
    let mut gpu = checked();
    let mut inputs = [0; 8];
    inputs[..3].copy_from_slice(&[CONTEXTS[0], 0x102, 1]);
    let request = HypercallRequest {
        unit: UnitId::new(0),
        number: GPU_CONTEXT_ATTRIBUTE,
        inputs,
        pc: 0,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    };
    let refused = gpu.rt.hypervisor.dispatch_with(&request, &gpu.rt.memory);
    let HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) = refused
    else {
        panic!("not refused: {refused:?}");
    };

    let mut gpu = checked();
    gpu.run(0, &[bind(), method(7, 0x924, &[0])].concat());
    let stop = GpuCommandStop::Method {
        subchannel: 7,
        method: 0x924,
        argument: 0,
        refusal: GpuMethodRefusal::Lv1(GpuSoftwareMethodError { what }),
    };
    let get = START + 8;
    let refused = RefusedGpuCommand { slot: 0, get, stop };
    assert_eq!(gpu.stop(), Some(refused));
    assert_eq!(gpu.rt.hypervisor.refusal(), None);
}
