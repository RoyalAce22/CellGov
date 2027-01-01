use std::cell::RefCell;

use cellgov_exec::{LocalDiagnostics, YieldReason};
use cellgov_lv2::PpuThreadAttrs;
use cellgov_ps3_abi::lv2::process::BOOT_PROCESS_PID;
use cellgov_ps3_abi::lv2::syscall::TTY_WRITE;
use cellgov_time::{Budget, InstructionCost};

use super::*;

#[derive(Default)]
struct GuestText(RefCell<Vec<(GuestStream, Vec<u8>)>>);

impl BootSink for GuestText {
    fn record(&self, _stream: Stream, _record: &cellgov_diag::Record) {}
    fn guest_text(&self, stream: GuestStream, bytes: &[u8]) {
        self.0.borrow_mut().push((stream, bytes.to_vec()));
    }
}

#[test]
fn a_module_start_write_gives_the_sink_every_byte_with_its_unit_and_channel() {
    let bytes = [b'a', 0x1b, 0xff].repeat(200);
    let mut mem = GuestMemory::new(0x1000);
    let range = ByteRange::new(GuestAddr::new(0x100), 600).unwrap();
    mem.apply_commit(range, &bytes).unwrap();
    let sink = GuestText::default();
    let args = [TTY_WRITE, 3, 0x100, 600, 0, 0, 0, 0, 0];
    let (process, unit) = (GuestProcess::Id(5), UnitId::new(7));
    handle_module_start_tty(&args, process, unit, Place::START, &mem, Vec::new(), &sink);
    let stream = GuestStream::Tty {
        process,
        unit: Some(unit),
        channel: 3,
    };
    assert_eq!(sink.0.into_inner(), [(stream, bytes)]);
}

/// A memory whose bytes at 0x100 are `text`.
fn memory_with(text: &[u8; 4]) -> GuestMemory {
    let mut mem = GuestMemory::new(0x1000);
    let range = ByteRange::new(GuestAddr::new(0x100), 4).unwrap();
    mem.apply_commit(range, text).unwrap();
    mem
}

#[test]
fn an_echo_reads_the_callers_own_space_and_takes_no_hypercall() {
    let mut rt = Runtime::new(memory_with(b"boot"), Budget::new(1), 1);
    let child = AddressSpaceId::new(1);
    rt.create_address_space_with(child, memory_with(b"kid\n"))
        .unwrap();
    let (in_boot, in_child) = (UnitId::new(3), UnitId::new(7));
    rt.assign_unit_space(in_child, child).unwrap();
    const CHILD_PID: u32 = 0x0100_0600;
    rt.lv2_host_mut().bind_unit_process(in_child, CHILD_PID);
    let cases: [(UnitId, u8, Option<&[u8; 4]>); 3] = [
        (in_boot, 0, Some(b"boot")),
        (in_child, 0, Some(b"kid\n")),
        (in_child, 1, None),
    ];
    for (unit, lev, expected) in cases {
        let result = ExecutionStepResult {
            yield_reason: YieldReason::Syscall,
            consumed_cost: InstructionCost::new(1),
            local_diagnostics: LocalDiagnostics::with_pc_lr_syscall_lev(0x40, 0, lev),
            fault: None,
            syscall_args: Some([TTY_WRITE, 0, 0x100, 4, 0, 0, 0, 0, 0]),
        };
        let sink = GuestText::default();
        echo_module_start_tty(&rt, unit, &result, Vec::new(), &sink).expect("the space is live");
        let pid = if unit == in_child {
            CHILD_PID
        } else {
            BOOT_PROCESS_PID
        };
        let stream = GuestStream::Tty {
            process: GuestProcess::Id(pid),
            unit: Some(unit),
            channel: 0,
        };
        let expected: Vec<_> = expected
            .map(|text| (stream, text.to_vec()))
            .into_iter()
            .collect();
        assert_eq!(sink.0.into_inner(), expected, "{unit:?} lev {lev}");
    }
}

/// The module_start entry point, and the floor of the mapped memory.
const ENTRY: u64 = 0x1_0000;
/// The base of the TLS area, clear of the entry.
const TLS: u64 = 0x2_0000;
/// Stores "hey\n" at 0x3_0000, writes it to channel 0, and returns. The
/// call stores its count over the text.
const STORE_THEN_WRITE: [u32; 10] = [
    0x3C80_0003, // lis r4, 3
    0x3CA0_6865, // lis r5, 0x6865
    0x60A5_790A, // ori r5, r5, 0x790A
    0x90A4_0000, // stw r5, 0(r4)
    0x3860_0000, // li r3, 0
    0x38A0_0004, // li r5, 4
    0x38C4_0000, // addi r6, r4, 0
    0x3960_0193, // li r11, 403
    0x4400_0002, // sc
    0x4E80_0020, // blr
];

/// Runs `code` as the module_start of the module `name` in a runtime that
/// `prepare` changes first. The code must return.
pub(super) fn run_code(
    name: &str,
    code: &[u32],
    prepare: impl FnOnce(&mut Runtime),
    sink: Rc<dyn BootSink>,
) {
    // No unit holds this id, so only the module_start unit runs.
    let owner = UnitId::new(7);
    let mut mem = GuestMemory::new(0x4_0000);
    for (word, addr) in code.iter().zip((ENTRY..).step_by(4)) {
        let range = ByteRange::new(GuestAddr::new(addr), 4).unwrap();
        mem.apply_commit(range, &word.to_be_bytes()).unwrap();
    }
    mem.declare_code(ENTRY, 4 * code.len() as u64);
    mem.unmap_below(ENTRY);
    mem.restrict_fetch();
    // The budget lets the store of `STORE_THEN_WRITE` and its `sc` run in one
    // step. Memory then holds the text only from the start of that step's
    // commit to the store of the count.
    let mut rt = Runtime::new(mem, Budget::new(256), 1_000);
    prepare(&mut rt);
    rt.lv2_host_mut().seed_primary_ppu_thread(
        owner,
        PpuThreadAttrs {
            entry: ENTRY,
            arg: 0,
            stack_base: 0x3_0000,
            stack_size: 0x1_0000,
            priority: 1000,
            tls_base: TLS as u32,
        },
    );
    let env = ModuleStartEnv {
        space: AddressSpaceId::BOOT,
        thread_owner: owner,
        pid: None,
        tls: TlsArea::above(TLS).expect("the TLS area is in range"),
        stack_pointer: 0x3_F000,
        break_pc: None,
        dump_mem_fault_ranges: Vec::new(),
        run_hle_stubbed: false,
        sink,
        ppu_tap: None,
        profile_mode: false,
    };
    let opd = LoadedOpd {
        code: ENTRY,
        toc: ENTRY + 0x8000,
    };
    let module = PrxLoadInfo {
        name: name.to_string(),
        stem: name.to_string(),
        base: ENTRY,
        data_end: TLS,
        toc: opd.toc,
        relocs_applied: 0,
        module_start: Some(opd),
        module_stop: None,
    };
    let outcome = run_module_start(&mut rt, &module, &env).expect("the module_start returns");
    assert!(matches!(outcome, ModuleStartOutcome::Completed { .. }));
}

#[test]
fn text_stored_in_the_step_of_its_write_reaches_the_sink_before_the_count_covers_it() {
    let sink = Rc::new(GuestText::default());
    run_code("tty_probe", &STORE_THEN_WRITE, |_| {}, sink.clone());
    let texts: Vec<_> = sink.0.borrow().iter().map(|(_, b)| b.clone()).collect();
    assert_eq!(texts, [b"hey\n"]);
}

#[path = "module_start_tty_dropped_tests.rs"]
mod dropped;
