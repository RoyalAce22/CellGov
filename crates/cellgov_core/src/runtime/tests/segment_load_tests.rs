//! A constructed kernel program loads a program segment through the runtime:
//! it starts the request, queues the blocks, and takes one interrupt for
//! each answer of a constructed service.

use std::sync::Arc;

use cellgov_lv1::{
    shadow_storage, EventReceivePort, InterruptChange, IrqStateBitmapKey,
    IrqStateBitmapRegistration, SegmentRefusal, SegmentRequest, SegmentService, SegmentStart,
    SpeChange, SpePage, SpePageError, SpeTables, StateChange, TransitionNotifier,
};
use cellgov_mem::{PageSize, Region};
use cellgov_ps3_abi::lv1::call::{
    AUTHENTICATE_PROGRAM_SEGMENT, CLEAR_SPE_INTERRUPT_STATUS, END_OF_INTERRUPT_EXT,
    LOGICAL_SPU_GET_MFC_CONTROL,
};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_time::usec_to_ticks;

use super::*;

#[path = "event_order_tests.rs"]
mod event_order;

#[path = "segment_held_back_tests.rs"]
mod held_back;

#[path = "segment_run_limit_tests.rs"]
mod run_limit;

/// The kernel's boot SPE and its class 2 outlet (`GAME_OS_SPE_CALLS`).
const SPE: u64 = 11;
const OUTLET: u64 = 15;

/// The plug of the notifier's port. The outlet has [`PLUG`].
const PORT_PLUG: u64 = 10;

/// An effective address is the real address with bit 0 set.
const EA: u64 = 1 << 63;
const BLOCK: u64 = 0x1_0000;
const HEADER: u64 = 0x1_1000;
const QUEUE: u64 = 0x1_2000;
const COMMANDS: u64 = 0x1_3000;
const RECORD: u64 = 0x1_4000;
const DATA: u64 = 0x1_5000;
const DESTINATION: u64 = 0x1_6000;

/// The bytes of each block, and what the service gives for them.
const BYTES: u64 = 16;
const ENCRYPTED: u8 = 0x5C;
const PLAIN: u8 = !ENCRYPTED;

const REQUEST_SC: u64 = 0x8000_0000_0004_EED8;

#[derive(Debug)]
struct Inverts;

impl SegmentService for Inverts {
    fn identity(&self) -> [u8; 32] {
        [1; 32]
    }
    fn start(&self, _: &SegmentRequest) -> Result<SegmentStart, SegmentRefusal> {
        Ok(SegmentStart::default())
    }
    fn plain_bytes(&self, _: &SegmentRequest, data: &[u8]) -> Result<Vec<u8>, SegmentRefusal> {
        Ok(data.iter().map(|byte| !byte).collect())
    }
}

fn search(_: &SpeTables, _: &GuestMemory, ea: u64, _: bool) -> Result<SpePage, SpePageError> {
    Ok(SpePage {
        ea: ea & !0xFFF,
        ra: ea & !EA & !0xFFF,
        len: 0x1000,
        entry_writes: Vec::new(),
    })
}

/// A runtime that holds the kernel's boot SPE, and the parameter block, the
/// header and the blocks of a request.
fn request_runtime(service: Option<Arc<dyn SegmentService>>) -> Runtime {
    let main = Region::new(0, 0x37_0000, "main", PageSize::Page4K);
    let mut memory = GuestMemory::from_regions(vec![main, shadow_storage()]).expect("the memory");
    let mut store = |at: u64, bytes: &[u8]| {
        let range = ByteRange::new(GuestAddr::new(at), bytes.len() as u64).expect("a range");
        memory.apply_commit(range, bytes).expect("a store");
    };
    let mask = PLUG_BIT | PLUG_BIT >> (PORT_PLUG - PLUG);
    store(BITMAP + IRQ_MASK_OFFSET, &mask.to_be_bytes());
    // The header's size, the program headers, and the size of segment 0.
    for (offset, value) in [(16, 0x80), (0x38, 0x40), (0x40 + 32, 2 * BYTES)] {
        store(HEADER + offset, &value.to_be_bytes());
    }
    let addresses = [HEADER, QUEUE, 0, DESTINATION, RECORD];
    for (offset, at) in (8..).step_by(8).zip(addresses) {
        store(BLOCK + offset, &(EA | at).to_be_bytes());
    }
    store(DATA, &[ENCRYPTED; 2 * BYTES as usize]);
    let mut rt = Runtime::new(memory, Budget::new(4), STEP_CAP);
    rt.set_mode(RuntimeMode::FullTrace);
    rt.set_hypervisor_firmware("4.93");
    rt.hypervisor.hold_boot_objects_below(OUTLET + 1);
    rt.set_spe_translator(search);
    if let Some(service) = service {
        rt.set_segment_service(service);
    }
    let key = IrqStateBitmapKey {
        ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
        thread: 1,
    };
    let connected = |id, plug| EventReceivePort {
        id,
        connection: Some(key),
        plug: plug as u8,
    };
    let changes: [StateChange; 4] = [
        InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
            key,
            lpar_address: BITMAP,
        })
        .into(),
        InterruptChange::OutletPlugConnect(connected(OUTLET, PLUG)).into(),
        InterruptChange::PlugConnect(connected(PORT, PORT_PLUG)).into(),
        SpeChange::NotifierSet(TransitionNotifier {
            spe: SPE,
            port: PORT,
            mask: 1,
        })
        .into(),
    ];
    for change in changes {
        rt.hypervisor.apply_change_unchecked(change);
    }
    rt
}

fn start() -> Step {
    let inputs = [SPE, EA | BLOCK];
    call(REQUEST_SC, AUTHENTICATE_PROGRAM_SEGMENT, &inputs)
}

/// The kernel's handler of the mailbox interrupt, and its end of interrupt.
fn handler() -> Vec<Step> {
    vec![
        call(SEND_SC, LOGICAL_SPU_GET_MFC_CONTROL, &[SPE, 0x4000]),
        call(SEND_SC, CLEAR_SPE_INTERRUPT_STATUS, &[SPE, 2, 1]),
        call(SEND_SC, END_OF_INTERRUPT_EXT, &[1, 1, PLUG]),
    ]
}

/// The stores that queue the block `index`: the fields, the ready halfword
/// with the last-block byte and the status 0x1000, and the link.
fn queue(index: u64, last: bool) -> Vec<Step> {
    let command = COMMANDS + index * 64;
    let link = if index == 0 { QUEUE } else { command - 8 };
    let last = if last { 0xFF } else { 0 };
    vec![
        Step::Store(1, command, 1 << 32 | BYTES),
        Step::Store(1, command + 8, EA | (DATA + index * BYTES)),
        Step::Store(1, command + 16, 1 << 48 | 1 << 40 | last << 32 | 0x1000),
        Step::Store(1, link, EA | command),
    ]
}

fn read(rt: &Runtime, at: u64, len: u64) -> Vec<u8> {
    let range = ByteRange::new(GuestAddr::new(at), len).expect("a range");
    rt.memory.read(range).expect("the bytes").into_owned()
}

#[test]
fn a_kernel_program_gets_the_plain_bytes_and_one_interrupt_for_each_answer() {
    let pause = || call(SEND_SC, PAUSE, &[1]);
    let mut script = vec![start(), pause()];
    script.extend(handler());
    script.extend(queue(0, false));
    script.push(pause());
    script.extend(handler());
    script.extend(queue(1, true));
    script.push(pause());
    script.push(call(SEND_SC, END_OF_INTERRUPT_EXT, &[1, 1, PORT_PLUG]));

    let mut rt = request_runtime(Some(Arc::new(Inverts)));
    let seen = register(&mut rt, 1, script, None);
    run(&mut rt);
    assert_eq!(rt.hypervisor().refusal(), None);
    let seen = seen.borrow();
    // Each of the three events ends a pause. This thread keeps EE set, so
    // each mailbox interrupt also comes again on the two returns before the
    // end of interrupt.
    assert_eq!((seen.pauses, seen.interrupts), (3, 3 + 2 * 2));
    // The step after each read of the mailbox takes the value in r4.
    let values = seen.writes.iter().filter(|writes| writes.contains(&(4, 6)));
    assert_eq!(values.count(), 2);
    assert_eq!(
        read(&rt, DESTINATION, 2 * BYTES),
        [PLAIN; 2 * BYTES as usize]
    );
    assert_eq!(read(&rt, COMMANDS + 20, 4), 0x1002u32.to_be_bytes());
    assert_eq!(read(&rt, COMMANDS + 64 + 20, 4), 0x1002u32.to_be_bytes());
    let spe = rt.hypervisor().groups().spe();
    assert!(spe.segments().loads().is_empty());
    assert!(spe.enabled().requests().requests().is_empty());
    assert!(rt.time().raw() > 3 * usec_to_ticks(100));
    // The full trace holds no run of plain bytes.
    let trace = rt.trace().bytes();
    assert!(!trace.is_empty());
    assert!(!trace.windows(4).any(|bytes| bytes == [PLAIN; 4]));
}

#[test]
fn a_request_with_no_service_stops_the_run_at_its_first_step() {
    let refusal = HypercallRefusal::UnmodelledInput {
        number: AUTHENTICATE_PROGRAM_SEGMENT,
        unit: UnitId::new(0),
        pc: REQUEST_SC,
        what: cellgov_diag::Gap::not_modelled(
            cellgov_diag::System::Lv1,
            "the program segment request of a type 1 SPE in a run that has no segment service",
        ),
    };
    // A paused thread leaves the step to the time warp. A running thread
    // passes its time in a commit, which can take the fast path.
    let passes = Step::Idle(usec_to_ticks(100) + 10);
    let rows = [
        ("paused", call(SEND_SC, PAUSE, &[1]), false),
        ("running", passes, false),
        ("running", passes, true),
    ];
    for (row, wait, fast) in rows {
        let mut rt = request_runtime(None);
        if fast {
            rt.set_mode(RuntimeMode::FaultDriven);
            rt.set_trivial_commit_fast_path(true);
        }
        register(&mut rt, 1, vec![start(), wait, Step::Idle(1)], None);
        for _ in 0..2 {
            assert_eq!(rt.hypervisor().refusal(), None, "{row}, fast {fast}");
            let mut step = rt.step().expect("a step");
            rt.commit_step(&mut step).expect("commit");
        }
        let landed = rt.hypervisor().refusal().is_some();
        assert_eq!(landed, row == "running", "{row}, fast {fast}");
        assert_eq!(rt.step().err(), Some(StepError::HypercallRefused), "{row}");
        assert_eq!(rt.hypervisor().refusal(), Some(refusal), "{row}");
    }
}

#[test]
fn a_request_whose_queue_the_spe_cannot_read_stops_the_run() {
    fn no_queue(
        tables: &SpeTables,
        memory: &GuestMemory,
        ea: u64,
        write: bool,
    ) -> Result<SpePage, SpePageError> {
        if ea & !EA == QUEUE {
            let what = "a constructed miss";
            return Err(SpePageError { what });
        }
        search(tables, memory, ea, write)
    }
    let mut rt = request_runtime(Some(Arc::new(Inverts)));
    rt.set_spe_translator(no_queue);
    register(&mut rt, 1, vec![start(), call(SEND_SC, PAUSE, &[1])], None);
    assert_eq!(run_to_error(&mut rt), StepError::HypercallRefused);
    let Some(HypercallRefusal::UnmodelledInput { number, what, .. }) = rt.hypervisor().refusal()
    else {
        panic!("{:?}", rt.hypervisor().refusal());
    };
    assert_eq!(number, AUTHENTICATE_PROGRAM_SEGMENT);
    assert_eq!(what.thing, "a constructed miss");
}
