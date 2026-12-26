//! An SPE that waits for a block takes a command at the tick at which
//! memory first holds it, linked and ready.

use cellgov_exec::{ProblemStateError, StopRegisters};
use cellgov_lv2::GroupState;

use super::*;

const STEP: u64 = usec_to_ticks(100);

/// The doubleword of a command with the ready halfword, the last-block byte
/// and the status 0x1000.
const READY: u64 = 1 << 48 | 1 << 40 | 0xFF << 32 | 0x1000;

fn store(rt: &mut Runtime, at: u64, value: u64) {
    let range = ByteRange::new(GuestAddr::new(at), 8).expect("a doubleword");
    rt.memory
        .apply_commit(range, &value.to_be_bytes())
        .expect("a store");
}

/// Stores a command at `command` that gives both blocks as one last block.
/// `ready` is the doubleword that [`READY`] describes.
fn store_command(rt: &mut Runtime, command: u64, ready: u64) {
    let fields = [1 << 32 | (2 * BYTES), EA | DATA, ready];
    for (at, value) in (command..).step_by(8).zip(fields) {
        store(rt, at, value);
    }
}

/// The tick at which the decrementer of thread 1 ends its second pause.
const WAKE: GuestTicks = GuestTicks::new(100 * STEP);

/// A runtime whose SPE waits for its first command at the queue head `head`,
/// while thread 1 waits in a `pause` in mode 0 until [`WAKE`]. The thread
/// then makes one `pause` in mode 1.
fn waiting(head: u64) -> Runtime {
    let mut rt = request_runtime(Some(Arc::new(Inverts)));
    connect(&mut rt);
    store(&mut rt, BLOCK + 16, EA | head);
    let pause = |mode| call(SEND_SC, PAUSE, &[mode]);
    let mut script = vec![start(), pause(1)];
    script.extend(handler());
    script.extend([pause(0), pause(1)]);
    let seen = register(&mut rt, 1, script, None);
    // The first pause is in mode 1, so it reads no deadline.
    seen.borrow_mut().decrementer_deadlines = vec![0, WAKE.raw()];
    for _ in 0..STEP_CAP {
        if seen.borrow().pauses == 2 {
            break;
        }
        let mut step = rt.step().expect("a step before the second pause");
        rt.commit_step(&mut step).expect("commit");
    }
    assert_eq!(seen.borrow().pauses, 2);
    assert_eq!(rt.registry().lowest_runnable_clock(), None);
    assert!(waits(&rt));
    rt
}

fn waits(rt: &Runtime) -> bool {
    let segments = rt.hypervisor().groups().spe().segments();
    segments.waits_for_command()
}

#[test]
fn a_landing_that_queues_a_command_starts_its_block_before_the_wakes_of_its_tick() {
    let ready_at_put = PUT[1] - 16;
    // Each row: the queue head, the command, the ready doubleword and the
    // head's link before the landing, and the bytes of the transfer and of
    // the two disk requests.
    let link = EA | COMMANDS;
    let rows = [
        ("link, transfer", PUT[1], COMMANDS, READY, 0, [link, 0, 0]),
        (
            "ready, transfer",
            QUEUE,
            ready_at_put,
            0,
            EA | ready_at_put,
            [READY, 0, 0],
        ),
        (
            "link, first disk request",
            BUFFERS[0],
            COMMANDS,
            READY,
            0,
            [0, link, 0],
        ),
        (
            "link, second disk request",
            BUFFERS[1],
            COMMANDS,
            READY,
            0,
            [0, 0, link],
        ),
    ];
    for (row, head, command, ready, linked, [put, first, second]) in rows {
        let mut rt = waiting(head);
        store_command(&mut rt, command, ready);
        store(&mut rt, head, linked);
        store(&mut rt, PUT[0], put);
        for (device, bytes) in DEVICES.into_iter().zip([first, second]) {
            let mut sector = vec![0; 512];
            sector[..8].copy_from_slice(&bytes.to_be_bytes());
            rt.set_sector_source(device, 2, Arc::new(SectorBytes(sector)));
        }
        make_due(&mut rt, WAKE, UnitId::new(99));

        // With no command found, the decrementer wake of the tick stops the
        // run.
        let (_, wakes) = rt.fire_due_events(WAKE);

        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        assert_eq!(wakes.len(), 1, "{row}");
        let block = GuestTicks::new(WAKE.raw() + STEP);
        assert_eq!(rt.next_segment_event(), Some(block), "{row}");
        // The end of the request ends the last pause.
        run(&mut rt);
        assert_eq!(
            read(&rt, DESTINATION, 2 * BYTES),
            [PLAIN; 2 * BYTES as usize],
            "{row}"
        );
    }
}

/// An SPU thread that exits in its first step with the status 0.
#[derive(Clone)]
struct Exits {
    id: UnitId,
    exited: bool,
}

impl ExecutionUnit for Exits {
    type Snapshot = ();
    fn unit_id(&self) -> UnitId {
        self.id
    }
    fn status(&self) -> UnitStatus {
        if self.exited {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }
    fn stop_registers(&self) -> Option<StopRegisters> {
        self.exited.then_some(StopRegisters {
            status: 0x102 << 16 | 0b10,
            npc: 0x40,
        })
    }
    fn read_out_mbox(&mut self) -> Result<Option<u32>, ProblemStateError> {
        Ok(Some(0))
    }
    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.exited = true;
        result(YieldReason::Finished, LocalDiagnostics::empty(), None)
    }
    fn snapshot(&self) {}
}

/// Queues a transfer of the link in `PUT[0]` to `PUT[1]` that lands at `tick`.
fn queue_link(rt: &mut Runtime, issuer: UnitId, tick: GuestTicks) {
    let [from, to] =
        PUT.map(|address| ByteRange::new(GuestAddr::new(address), 8).expect("a doubleword"));
    let put = DmaRequest::new(DmaDirection::Put, from, to, issuer).expect("a put");
    rt.dma_queue.enqueue(DmaCompletion::new(put, tick), None);
}

#[test]
fn an_exit_that_lands_the_link_of_a_command_starts_its_block_in_the_same_commit() {
    let mut rt = waiting(PUT[1]);
    store_command(&mut rt, COMMANDS, READY);
    store(&mut rt, PUT[0], EA | COMMANDS);
    let spu = rt.register_unit_with(|id| Exits { id, exited: false });
    let groups = rt.lv2_host_mut().thread_groups_mut();
    let group = groups.create(1).expect("a group id");
    groups.get_mut(group).expect("the group").state = GroupState::Running;
    groups.record_spu(spu, group, 0).expect("the SPU joins");
    let late = GuestTicks::new(rt.time().raw() + 10 * STEP);
    queue_link(&mut rt, spu, late);

    let mut step = rt.step().expect("the exit");
    assert_eq!(step.unit, spu);
    rt.commit_step(&mut step).expect("commit");

    assert_eq!(rt.dma_queue.len(), 0);
    let block = GuestTicks::new(rt.time().raw() + STEP);
    assert_eq!(rt.next_segment_event(), Some(block));
}

#[test]
fn a_batch_that_queues_a_command_starts_its_block_at_its_own_tick_after_an_earlier_event() {
    // The step stores the link and makes a call, and a transfer lands at an
    // earlier tick than the commit.
    const COST: u64 = 10;
    let mut rt = waiting(QUEUE);
    store_command(&mut rt, COMMANDS, READY);
    let mut args = [0; 9];
    args[0] = SEND_EVENT_LOCALLY;
    args[1] = PORT;
    let script = vec![Step::CallCosting(COST, SEND_SC, args)];
    let (caller, _) = spawn(&mut rt, 0, script, None, KERNEL_MSR, 0);
    let start = rt.time().raw();
    queue_link(&mut rt, UnitId::new(99), GuestTicks::new(start + COST / 2));
    let step = rt.step().expect("the call");
    assert_eq!((step.unit, rt.dma_queue.len()), (caller, 1));
    let link = Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(QUEUE), 8).expect("a doubleword"),
        bytes: WritePayload::new((EA | COMMANDS).to_be_bytes().to_vec()),
        source: caller,
        source_time: GuestTicks::ZERO,
    };

    rt.commit_unchecked(&step.result, &[link]).expect("commit");

    assert_eq!(rt.dma_queue.len(), 0);
    assert_eq!(rt.time().raw(), start + COST);
    let block = GuestTicks::new(start + COST + STEP);
    assert_eq!(rt.next_segment_event(), Some(block));
}
