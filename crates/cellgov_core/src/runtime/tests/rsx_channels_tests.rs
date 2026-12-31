use super::*;
use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_effects::WritePayload;
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, SaveRestore,
    UnitStatus, YieldReason,
};
use cellgov_lv1::{
    allocated_storage, install_gpu_memory, page_table_storage, shadow_storage,
    HypercallDisposition, HypercallRequest,
};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::{
    ALLOCATE_MEMORY, GPU_CONTEXT_ALLOCATE, GPU_CONTEXT_ATTRIBUTE, GPU_CONTEXT_FREE,
    GPU_CONTEXT_IOMAP, GPU_MEMORY_ALLOCATE, GPU_OPEN,
};
use cellgov_time::{Budget, GuestTicks};

use crate::StepError;

#[path = "rsx_channels_console_tests.rs"]
mod console;

#[path = "rsx_channels_flip_tests.rs"]
mod flip;

const CONTEXTS: [u64; 2] = [0x5555_5555, 0x5555_5554];

/// The offset at which the FIFO of each context starts.
const START: u32 = 0x1000;

/// `PUT` of the first and of the second context.
const PUTS: [u64; 2] = [0x280_00C0_0040, 0x280_00C0_1040];

const LABELS: [u64; 2] = [0x280_8FE0_0000, 0x280_8FE1_0000];
const DEVICE_8: u64 = 0x280_8FF1_0000;

const RETURN: u32 = 0x0002_0000;

/// A unit that runs and changes nothing.
#[derive(Clone)]
struct Idle(UnitId);

impl ExecutionUnit for Idle {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.0
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn system_call_save_restore(&self) -> Option<SaveRestore> {
        Some(SaveRestore { srr0: 0, srr1: 0 })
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

fn range(at: u64, length: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(at), length).expect("a range")
}

/// The words of `method` of `subchannel` with `arguments`.
fn method(subchannel: u32, method: u32, arguments: &[u32]) -> Vec<u32> {
    let header = (arguments.len() as u32) << 18 | subchannel << 13 | method;
    [&[header], arguments].concat()
}

fn jump(offset: u32) -> Vec<u32> {
    vec![0x2000_0000 | offset]
}

fn call(offset: u32) -> Vec<u32> {
    vec![offset | 2]
}

/// The commands with which the shell waits until `entry` of device 8 holds
/// `value`. Facts: `vsh.gpu_commands.channel_acquire`.
fn acquire(entry: u32, value: u32) -> Vec<u32> {
    [
        method(0, 0x60, &[0x5661_6661]),
        method(0, 0x64, &[entry << 4]),
        method(0, 0x68, &[value]),
        method(0, 0x60, &[0x6661_6661]),
    ]
    .concat()
}

/// The commands with which the shell stores `value` in `entry` of device 8.
/// Facts: `vsh.gpu_commands.channel_release`.
fn release(entry: u32, value: u32) -> Vec<u32> {
    [
        method(0, 0x60, &[0x5661_6661]),
        method(0, 0x64, &[entry << 4]),
        method(0, 0x6C, &[value]),
        method(0, 0x60, &[0x6661_6661]),
    ]
    .concat()
}

/// A runtime with one unit and two GPU contexts at 4.93. The I/O window of
/// each context starts with 1 MB of the memory region.
struct Gpu {
    rt: Runtime,
    /// The real address of the first byte of each window.
    windows: [u64; 2],
}

impl Gpu {
    /// The contexts with no FIFO set-up.
    fn with_contexts() -> Self {
        let regions = vec![page_table_storage(), shadow_storage(), allocated_storage()];
        let mut memory = GuestMemory::from_regions(regions).expect("the storages");
        install_gpu_memory(&mut memory, "4.93").expect("the GPU's memory");
        let mut rt = Runtime::new(memory, Budget::new(4), 100);
        rt.hypervisor.set_firmware("4.93");
        rt.register_unit_with(Idle);
        rt.step().expect("the first step");
        let mut gpu = Self {
            rt,
            windows: [0; 2],
        };
        gpu.hypercall(ALLOCATE_MEMORY, &[0x20_0000, 20]);
        let region = gpu.rt.hypervisor.memory().regions()[0];
        let storage = gpu.rt.hypervisor.memory().storage_of(&region);
        let storage = storage.expect("the region's storage");
        gpu.windows = [storage, storage + 0x10_0000];
        gpu.hypercall(GPU_OPEN, &[]);
        gpu.hypercall(GPU_MEMORY_ALLOCATE, &[0x10_0000]);
        for (index, context) in CONTEXTS.into_iter().enumerate() {
            gpu.hypercall(GPU_CONTEXT_ALLOCATE, &[0x5A5A_5A5A, 0x820]);
            let page = region.lpar_address + 0x10_0000 * index as u64;
            gpu.hypercall(GPU_CONTEXT_IOMAP, &[context, 0, page, 0x10_0000, 0]);
        }
        gpu
    }

    /// The contexts, each with a FIFO that is empty at [`START`].
    fn new() -> Self {
        let mut gpu = Self::with_contexts();
        for context in 0..2 {
            gpu.set_up(context, START);
        }
        gpu
    }

    /// Runs the FIFO set-up of `context` at `offset`, with `REF` 0.
    fn set_up(&mut self, context: usize, offset: u32) {
        let offset = u64::from(offset);
        let context = CONTEXTS[context];
        let writes = self.hypercall(GPU_CONTEXT_ATTRIBUTE, &[context, 1, offset, offset, 0]);
        self.rt.restart_gpu_channels(&writes);
    }

    /// Sends the call, which must succeed, lands its writes and returns them.
    fn hypercall(&mut self, number: u64, given: &[u64]) -> Vec<Effect> {
        let mut inputs = [0; 8];
        inputs[..given.len()].copy_from_slice(given);
        let request = HypercallRequest {
            unit: UnitId::new(0),
            number,
            inputs,
            pc: 0,
            lr: 0,
            thread: Some(0),
            problem_state: false,
            tick: GuestTicks::ZERO,
            time_base: 0,
        };
        let answer = match self.rt.hypervisor.dispatch_with(&request, &self.rt.memory) {
            HypercallDisposition::Answered(answer) => answer,
            other => panic!("not answered: {other:?}"),
        };
        assert_eq!(answer.r3, 0, "call {number}");
        for effect in &answer.effects {
            let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
                panic!("not a write: {effect:?}");
            };
            let landed = self.rt.memory.apply_commit(*range, bytes.bytes());
            landed.expect("the write of the answer");
        }
        answer.effects
    }

    /// Puts `words` at `offset` in the window of `context`, with no commit.
    /// The result is the offset past them.
    fn place(&mut self, context: usize, offset: u32, words: &[u32]) -> u32 {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
        let at = range(
            self.windows[context] + u64::from(offset),
            bytes.len() as u64,
        );
        self.rt.memory.apply_commit(at, &bytes).expect("the words");
        offset + bytes.len() as u32
    }

    /// Commits a batch of the unit that stores each `bytes` at its address.
    fn commit(&mut self, stores: &[(u64, &[u8])]) {
        let effects: Vec<Effect> = stores
            .iter()
            .map(|&(at, bytes)| {
                Effect::shared_write(
                    range(at, bytes.len() as u64),
                    WritePayload::from_slice(bytes),
                    UnitId::new(0),
                    GuestTicks::ZERO,
                )
            })
            .collect();
        let result = ExecutionStepResult::spent(YieldReason::BudgetExhausted, Budget::new(4));
        self.rt.commit_unchecked(&result, &effects).expect("commit");
    }

    fn store(&mut self, at: u64, value: u32) {
        self.commit(&[(at, &value.to_be_bytes())]);
    }

    /// Stores `put` in `PUT` of `context`.
    fn kick(&mut self, context: usize, put: u32) {
        self.store(PUTS[context], put);
    }

    /// Queues `words` at [`START`] and starts them.
    fn run(&mut self, context: usize, words: &[u32]) -> u32 {
        let put = self.place(context, START, words);
        self.kick(context, put);
        put
    }

    fn word(&self, at: u64) -> u32 {
        self.rt.gpu_word(at).expect("storage")
    }

    fn get(&self, context: usize) -> u32 {
        self.word(PUTS[context] + 4)
    }

    fn reference(&self, context: usize) -> u32 {
        self.word(PUTS[context] + 8)
    }

    fn stop(&self) -> Option<RefusedGpuCommand> {
        self.rt.refused_gpu_command()
    }
}

#[test]
fn a_store_to_put_runs_the_commands_and_ends_each_wait_of_the_shell() {
    // Facts: `topic:vsh.gpu_commands`.
    for context in [0, 1] {
        let mut gpu = Gpu::new();
        let commands = [
            method(1, 0, &[0x3133_7000]),
            method(0, 0x60, &[0x6661_6661]),
            method(1, 0x1A4, &[0x6660_6660]),
            // The label 66 of the channel class.
            method(0, 0x64, &[66 << 4]),
            method(0, 0x6C, &[0x1234_5678]),
            // The label 65 of the 3D class, with the bytes 0 and 2 of 1
            // exchanged.
            method(1, 0x1D6C, &[65 << 4]),
            method(1, 0x1D70, &[0x0001_0000]),
            method(0, 0x50, &[0xFFFF_FFFF]),
        ]
        .concat();
        let time = gpu.rt.time();
        let put = gpu.run(context, &commands);
        assert_eq!(gpu.stop(), None);
        assert_eq!(gpu.get(context), put);
        assert_eq!(gpu.reference(context), 0xFFFF_FFFF);
        assert_eq!(gpu.word(LABELS[context] + (66 << 4)), 0x1234_5678);
        assert_eq!(gpu.word(LABELS[context] + (65 << 4)), 1);
        assert_eq!(gpu.rt.time(), time, "a command takes no time");

        let other = 1 - context;
        assert_eq!(gpu.get(other), START);
        assert_eq!(gpu.word(LABELS[other] + (65 << 4)), 0x1337_C0D3);

        // The shell takes the label back, and no command stores it again.
        gpu.store(LABELS[context] + (65 << 4), 0);
        assert_eq!(gpu.word(LABELS[context] + (65 << 4)), 0);
        assert_eq!(gpu.rt.step().map(|_| ()), Ok(()));
    }
}

/// What makes the semaphore hold the value that an acquire waits for.
#[derive(Debug, Clone, Copy)]
enum End {
    GuestStore,
    OtherContext,
    TransferBeforeStep,
    TransferAfterWarp,
}

#[test]
fn an_acquire_waits_until_a_store_a_context_or_a_transfer_gives_the_value() {
    for end in [
        End::GuestStore,
        End::OtherContext,
        End::TransferBeforeStep,
        End::TransferAfterWarp,
    ] {
        let mut gpu = Gpu::new();
        let commands = [acquire(3, 5), method(0, 0x50, &[7])].concat();
        let put = gpu.run(0, &commands);
        // Only the value that the acquire names ends the wait.
        for wrong in [0, 4, 6] {
            gpu.store(DEVICE_8 + 0x30, wrong);
            assert_eq!((gpu.get(0), gpu.reference(0)), (put, 0), "{end:?}");
        }
        // The other context waits too, for a value that no one stores.
        let second = gpu.place(1, START, &acquire(4, 6));
        gpu.kick(1, second);
        match end {
            End::GuestStore => gpu.store(DEVICE_8 + 0x30, 5),
            End::OtherContext => {
                let after = gpu.place(1, START, &release(3, 5));
                gpu.set_up(1, START);
                gpu.kick(1, after);
            }
            End::TransferBeforeStep | End::TransferAfterWarp => {
                let unit = UnitId::new(0);
                let (local, main) = (range(0, 4), range(DEVICE_8 + 0x30, 4));
                let put = DmaRequest::new(DmaDirection::Put, local, main, unit);
                let mut due = gpu.rt.time();
                if matches!(end, End::TransferAfterWarp) {
                    due = GuestTicks::new(due.raw() + 1_000);
                    let registry = &mut gpu.rt.registry;
                    registry.set_status_override(unit, UnitStatus::Blocked);
                }
                let done = DmaCompletion::new(put.expect("a transfer"), due);
                gpu.rt.dma_queue.enqueue(done, Some(vec![0, 0, 0, 5]));
                let step = gpu.rt.step().expect("a step");
                assert!(step.time_after >= due, "{end:?}");
            }
        }
        assert_eq!(gpu.stop(), None, "{end:?}");
        assert_eq!((gpu.get(0), gpu.reference(0)), (put, 7), "{end:?}");
    }
}

#[test]
fn get_goes_past_a_method_that_does_not_run_until_the_cache_holds_512_methods() {
    // Facts: `lv1.gpu.channel_objects.setup_cache`.
    // The select, the offset and the acquire. The first two leave the cache.
    let wait = acquire(3, 5)[..6].to_vec();
    let fail = method(0, 0x60, &[0x6660_6660]);
    // Each row: the commands that end in the method that does not run, the
    // number of reference writes after it, whether one command holds them
    // all, and the number of words that the FIFO reads after it.
    let rows = [
        (&wait, 511, false, 2 * 511),
        (&wait, 512, false, 2 * 511),
        (&wait, 600, true, 1 + 511),
        (&fail, 511, false, 2 * 511),
        (&fail, 512, false, 2 * 511),
    ];
    for (first, writes, one_command, words) in rows {
        let mut gpu = Gpu::new();
        let rest = if one_command {
            [vec![0x4000_0050 | writes << 18], (1..=writes).collect()].concat()
        } else {
            (1..=writes).flat_map(|value| [0x4_0050, value]).collect()
        };
        let put = gpu.run(0, &[first.clone(), rest].concat());
        let row = format!("{:#x} {writes} {one_command}", first[1]);
        let full = START + 4 * (first.len() as u32 + words);
        assert_eq!((gpu.stop(), gpu.get(0)), (None, full), "{row}");
        assert_eq!(gpu.reference(0), 0, "{row}");
        gpu.store(DEVICE_8 + 0x30, 5);
        let end = if first == &wait {
            (put, writes)
        } else {
            (full, 0)
        };
        assert_eq!((gpu.get(0), gpu.reference(0)), end, "{row}");
    }
}

#[test]
fn the_channel_runs_the_words_that_the_fifo_read_before_the_guest_changed_them() {
    let mut gpu = Gpu::new();
    let wait = acquire(3, 5);
    let put = gpu.run(0, &[wait.clone(), method(0, 0x50, &[7])].concat());
    let words = wait.len() as u32 + 2;
    gpu.place(0, START, &vec![0x8000_0000; words as usize]);
    gpu.store(DEVICE_8 + 0x30, 5);
    assert_eq!((gpu.stop(), gpu.get(0)), (None, put));
    assert_eq!(gpu.reference(0), 7);
}

#[test]
fn a_set_up_drops_the_open_command_and_the_methods_that_did_not_run() {
    // Facts: `lv1.gpu.channel_objects.setup_state`.
    let mut gpu = Gpu::new();
    // PUT comes after the first of the two arguments.
    gpu.run(0, &[acquire(3, 5), vec![0x8_0050, 7]].concat());
    gpu.set_up(0, START);
    gpu.store(DEVICE_8 + 0x30, 5);
    assert_eq!((gpu.get(0), gpu.reference(0)), (START, 0));
    let put = gpu.run(0, &method(0, 0x50, &[9]));
    assert_eq!((gpu.stop(), gpu.get(0)), (None, put));
    assert_eq!(gpu.reference(0), 9);
}

#[test]
fn a_command_goes_on_when_put_moves_past_its_arguments() {
    // Facts: `hw.rsx.fifo_times.inside_arguments`.
    let mut gpu = Gpu::new();
    let end = gpu.place(0, START, &[0x4008_0050, 3, 4]);
    for (put, reference) in [(START + 4, 0), (START + 8, 3), (end, 4)] {
        gpu.kick(0, put);
        assert_eq!((gpu.stop(), gpu.get(0)), (None, put));
        assert_eq!(gpu.reference(0), reference);
    }
}

#[test]
fn two_contexts_that_wait_for_each_other_run_in_one_commit() {
    let mut gpu = Gpu::new();
    let first = [release(1, 1), acquire(2, 1), release(3, 1), acquire(4, 1)].concat();
    let second = [
        acquire(1, 1),
        release(2, 1),
        acquire(3, 1),
        release(4, 1),
        method(0, 0x50, &[9]),
    ]
    .concat();
    let puts = [gpu.place(0, START, &first), gpu.place(1, START, &second)];
    gpu.commit(&[
        (PUTS[0], &puts[0].to_be_bytes()),
        (PUTS[1], &puts[1].to_be_bytes()),
    ]);
    assert_eq!([gpu.get(0), gpu.get(1)], puts);
    assert_eq!(gpu.reference(1), 9);
}

#[test]
fn the_fifo_follows_jumps_and_one_subroutine() {
    let mut gpu = Gpu::new();
    // The subroutine lies below GET, and it ends the first run inside it.
    gpu.place(
        0,
        0x800,
        &[method(0, 0x50, &[1]), method(0, 0x50, &[2]), vec![RETURN]].concat(),
    );
    let after = gpu.place(0, START, &call(0x800));
    gpu.place(0, after, &[method(0, 0x50, &[3]), jump(0x400)].concat());
    gpu.kick(0, 0x808);
    assert_eq!((gpu.get(0), gpu.reference(0)), (0x808, 1));
    gpu.kick(0, after);
    assert_eq!((gpu.get(0), gpu.reference(0)), (after, 2));
    // PUT is below GET: the FIFO turns over.
    gpu.place(0, 0x400, &method(0, 0x50, &[4]));
    gpu.kick(0, 0x408);
    assert_eq!((gpu.get(0), gpu.reference(0)), (0x408, 4));
    assert_eq!(gpu.stop(), None);
}

#[test]
fn a_jump_to_itself_waits_until_the_guest_changes_it() {
    let mut gpu = Gpu::new();
    let put = gpu.run(0, &[jump(START), method(0, 0x50, &[1])].concat());
    assert_eq!((gpu.stop(), gpu.get(0)), (None, START));
    gpu.store(gpu.windows[0] + u64::from(START), 0x2000_0000 | (START + 4));
    assert_eq!((gpu.get(0), gpu.reference(0)), (put, 1));
}

#[test]
fn the_channel_runs_the_methods_before_a_jump_to_itself_while_get_stays_there() {
    let mut gpu = Gpu::new();
    let first = [acquire(3, 5), method(0, 0x50, &[6]), method(0, 0x50, &[7])].concat();
    let at = START + 4 * first.len() as u32;
    let put = gpu.run(0, &[first, jump(at), method(0, 0x50, &[8])].concat());
    assert_eq!((gpu.stop(), gpu.get(0), gpu.reference(0)), (None, at, 0));
    gpu.store(DEVICE_8 + 0x30, 5);
    assert_eq!((gpu.stop(), gpu.get(0), gpu.reference(0)), (None, at, 7));
    gpu.store(gpu.windows[0] + u64::from(at), jump(at + 4)[0]);
    assert_eq!((gpu.stop(), gpu.get(0)), (None, put));
    assert_eq!(gpu.reference(0), 8);
}

#[test]
fn no_channel_runs_while_the_fifo_is_paused() {
    let mut gpu = Gpu::new();
    gpu.hypercall(GPU_CONTEXT_ATTRIBUTE, &[CONTEXTS[0], 2]);
    let put = gpu.run(0, &method(0, 0x50, &[1]));
    // The pause of one context holds the FIFO of the other one too.
    let other = gpu.run(1, &method(0, 0x50, &[2]));
    assert_eq!((gpu.get(0), gpu.reference(0)), (START, 0));
    assert_eq!((gpu.get(1), gpu.reference(1)), (START, 0));
    gpu.hypercall(GPU_CONTEXT_ATTRIBUTE, &[CONTEXTS[0], 3]);
    gpu.commit(&[]);
    assert_eq!((gpu.get(0), gpu.reference(0)), (put, 1));
    assert_eq!((gpu.get(1), gpu.reference(1)), (other, 2));
}

#[test]
fn a_command_that_the_model_does_not_run_stops_the_run_with_its_reason() {
    use GpuCommandStop as Stop;
    let no_page = |offset| Stop::Read {
        offset,
        error: GpuIoError::NoPage,
    };
    // Each row: the commands, the offset of the refused command, the words
    // that GET is past it, and the reason.
    let rows = [
        (vec![0x8000_0000], START, 0, Stop::Header(0x8000_0000)),
        (vec![RETURN], START, 0, Stop::ReturnOutside),
        (call(START), START, 0, Stop::NestedCall),
        (jump(0x10_0000), 0x10_0000, 0, no_page(0x10_0000)),
        // The arguments of the last command of the window lie past it.
        (jump(0xF_FFFC), 0xF_FFFC, 1, no_page(0x10_0000)),
        // The second method lies past the last one of a subchannel.
        (
            [method(0, 0x60, &[0x6660_6660]), vec![0x8_1FFC, 0, 0]].concat(),
            START + 8,
            0,
            Stop::Header(0x8_1FFC),
        ),
        (
            [jump(START + 8), vec![0], jump(START)].concat(),
            START,
            0,
            Stop::NoEnd,
        ),
        (
            [method(0, 0x50, &[3]), method(7, 0x54, &[4])].concat(),
            START + 8,
            1,
            Stop::Method {
                subchannel: 7,
                method: 0x54,
                argument: 4,
                refusal: GpuMethodRefusal::UnmodelledChannelMethod,
            },
        ),
        // The release runs after the FIFO read its argument.
        (
            method(0, 0x6C, &[5]),
            START,
            2,
            Stop::Method {
                subchannel: 0,
                method: 0x6C,
                argument: 5,
                refusal: GpuMethodRefusal::SemaphoreObject(None),
            },
        ),
    ];
    for (commands, get, past, stop) in rows {
        let mut gpu = Gpu::new();
        gpu.place(0, 0xF_FFFC, &[0x4_0050]);
        gpu.run(0, &commands);
        let refused = RefusedGpuCommand { slot: 0, get, stop };
        assert_eq!(gpu.stop(), Some(refused));
        let text = format!("GPU context 0 at offset {get:#x}: {stop}");
        assert_eq!(refused.to_string(), text);
        assert_eq!(gpu.get(0), get + 4 * past, "{stop:?}");
        let step = gpu.rt.step().map(|_| ());
        assert_eq!(step, Err(StepError::GpuCommandRefused), "{stop:?}");
        assert_eq!(gpu.stop(), Some(refused), "{stop:?}");
    }
}

#[test]
fn a_guest_store_that_is_not_the_word_put_of_a_set_up_channel_stops_the_run() {
    let put = PUTS[0];
    // Each row: whether the channel had its set-up, the address, the number
    // of bytes, and whether the run stops.
    let rows = [
        (true, put, 4, false),
        (false, put, 4, true),
        (true, put, 2, true),
        (true, put + 2, 2, true),
        (true, put, 8, true),
        (true, put + 4, 0, false),
        (true, put + 4, 4, true),
        (true, put + 8, 4, true),
        (true, put + 11, 1, true),
        // The third slot has no context.
        (true, put + 0x2000, 4, true),
    ];
    for (set_up, address, length, stops) in rows {
        for transfer in [false, true] {
            let mut gpu = if set_up {
                Gpu::new()
            } else {
                Gpu::with_contexts()
            };
            let get = gpu.get(0);
            let bytes = &[0, 0, 0x10, 0, 0, 0, 0, 0][..length as usize];
            if transfer {
                let unit = UnitId::new(0);
                let (local, main) = (range(0, length), range(address, length));
                let put = DmaRequest::new(DmaDirection::Put, local, main, unit);
                let done = DmaCompletion::new(put.expect("a transfer"), gpu.rt.time());
                gpu.rt.dma_queue.enqueue(done, Some(bytes.to_vec()));
                gpu.commit(&[]);
            } else {
                gpu.commit(&[(address, bytes)]);
            }
            let stop = GpuCommandStop::WordStore { address, length };
            let row = format!("{address:#x} {length} {set_up} {transfer}");
            let found = gpu.stop();
            let slot = ((address - put) / 0x1000) as u32;
            // The refusal names the value of GET after the store landed.
            let held = gpu.word(put + u64::from(slot) * 0x1000 + 4);
            let refused = RefusedGpuCommand {
                slot,
                get: held,
                stop,
            };
            assert_eq!(found, stops.then_some(refused), "{row}");
            if !stops {
                assert_eq!(gpu.get(0), get, "{row}");
            }
        }
    }
    let mut gpu = Gpu::new();
    for context in CONTEXTS {
        gpu.hypercall(GPU_CONTEXT_FREE, &[context]);
    }
    gpu.store(put, START);
    let (address, length) = (put, 4);
    let stop = gpu.stop().map(|refused| refused.stop);
    assert_eq!(stop, Some(GpuCommandStop::WordStore { address, length }));

    // A conditional store is a guest store too.
    let mut gpu = Gpu::new();
    let (address, length) = (put + 4, 4);
    let conditional = Effect::ConditionalStore {
        range: range(address, length),
        bytes: WritePayload::from_slice(&START.to_be_bytes()),
        source: UnitId::new(0),
        source_time: GuestTicks::ZERO,
    };
    let result = ExecutionStepResult::spent(YieldReason::BudgetExhausted, Budget::new(4));
    gpu.rt
        .commit_unchecked(&result, &[conditional])
        .expect("commit");
    let stop = gpu.stop().map(|refused| refused.stop);
    assert_eq!(stop, Some(GpuCommandStop::WordStore { address, length }));

    // The offset of the set-up and `PUT`. In the second row the two have the
    // same low bits.
    for (get, past) in [(START, START + 2), (START + 2, START + 6)] {
        let mut gpu = Gpu::new();
        gpu.set_up(0, get);
        gpu.kick(0, past);
        let refused = RefusedGpuCommand {
            slot: 0,
            get,
            stop: GpuCommandStop::Unaligned(past),
        };
        assert_eq!(gpu.stop(), Some(refused), "{get:#x}");
    }
}

#[test]
fn a_put_that_leaves_the_fifo_words_is_refused_whole_so_no_front_of_it_lands() {
    let gpu = Gpu::new();
    let put = PUTS[0];
    for (address, length, refused) in [
        (put, 12, false),
        (put, 16, true),
        (put + 8, 8, true),
        (put - 8, 16, true),
    ] {
        let fault = cellgov_dma::range_fault(&gpu.rt.memory, range(address, length), true);
        assert_eq!(fault.is_some(), refused, "{address:#x} {length}");
    }
}

#[test]
fn a_set_up_with_the_same_words_starts_the_methods_of_its_own_channel_and_keeps_the_offset() {
    let mut gpu = Gpu::new();
    let commands = [
        method(0, 0x64, &[0x420]),
        method(0, 0x60, &[0x6661_6661]),
        method(0, 0x60, &[0x6660_6660]),
        method(0, 0x50, &[1]),
    ]
    .concat();
    for context in [0, 1] {
        let put = gpu.run(context, &commands);
        assert_eq!((gpu.get(context), gpu.reference(context)), (put, 0));
    }
    // The set-up changes no word: PUT and GET keep their value, and REF is 0.
    let words = gpu.rt.fifo_words(0);
    let end = gpu.get(0);
    let start = u64::from(end);
    let result = ExecutionStepResult {
        yield_reason: YieldReason::Syscall,
        local_diagnostics: LocalDiagnostics::with_pc_lr_syscall_lev(0, 0, 1),
        syscall_args: Some([
            GPU_CONTEXT_ATTRIBUTE,
            CONTEXTS[0],
            1,
            start,
            start,
            0,
            0,
            0,
            0,
        ]),
        ..ExecutionStepResult::spent(YieldReason::BudgetExhausted, Budget::new(4))
    };
    gpu.rt.dispatch_hypercall(&result, UnitId::new(0));
    assert_eq!(gpu.rt.fifo_words(0), words);
    assert_eq!(words, Some([end, end]));
    assert_eq!(gpu.reference(0), 0);
    for context in [0, 1] {
        let after = [method(0, 0x6C, &[9]), method(0, 0x50, &[2])].concat();
        let at = gpu.get(context);
        let put = gpu.place(context, at, &after);
        gpu.kick(context, put);
        assert_eq!((gpu.stop(), gpu.get(context)), (None, put));
    }
    assert_eq!([gpu.reference(0), gpu.reference(1)], [2, 0]);
    let released = LABELS.map(|labels| gpu.word(labels + 0x420) == 9);
    assert_eq!(released, [true, false]);
}

#[test]
fn the_free_of_a_context_drops_its_channel() {
    let mut gpu = Gpu::new();
    gpu.run(1, &method(1, 0, &[0x3133_7000]));
    assert_eq!(gpu.rt.gpu.channels.keys().copied().collect::<Vec<_>>(), [1]);
    gpu.hypercall(GPU_CONTEXT_FREE, &[CONTEXTS[1]]);
    gpu.commit(&[]);
    assert!(gpu.rt.gpu.channels.is_empty());
}

#[test]
fn the_channels_move_the_state_hash_and_come_back_with_a_snapshot() {
    let mut gpu = Gpu::new();
    let before = gpu.rt.sync_state_hash();
    let start = gpu.rt.snapshot();
    let put = gpu.run(0, &method(0, 0x64, &[0x30]));
    let channel = gpu.rt.gpu.channels[&0].clone();
    let after = gpu.rt.sync_state_hash();
    assert_ne!(after, before);
    let end = gpu.rt.snapshot();
    // The words of the run are in the hash as memory. Without the channel
    // alone, the hash changes too.
    gpu.rt.gpu.channels.clear();
    assert_ne!(gpu.rt.sync_state_hash(), after);
    gpu.rt.restore_into(&start);
    assert_eq!(gpu.rt.sync_state_hash(), before);
    assert!(gpu.rt.gpu.channels.is_empty());
    gpu.rt.restore_into(&end);
    assert_eq!(gpu.rt.sync_state_hash(), after);
    assert_eq!(gpu.rt.gpu.channels[&0], channel);
    assert_eq!(gpu.get(0), put);
    // The walk makes no channel for an empty FIFO.
    let term = value_term(source::GPU_CHANNEL, 0, &channel);
    assert_eq!(gpu.rt.gpu.sync_term(), term);
}
