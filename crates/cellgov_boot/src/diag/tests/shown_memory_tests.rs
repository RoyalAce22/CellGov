//! The fault, commit-fault, exit and trace reports mark each dump of guest
//! memory, and only a dump.

use std::cell::RefCell;

use cellgov_core::{AddressSpaceId, CommitError, Runtime};
use cellgov_effects::FaultKind;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionStepResult, FaultRegisterDump, LocalDiagnostics, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::exec::PpuFault;
use cellgov_ps3_abi::lv2::syscall::TTY_WRITE;
use cellgov_time::{Budget, InstructionCost};

use super::*;
use crate::step_loop::PcRing;
use crate::{BootSink, GuestStream, Stream};
use cellgov_diag::Record;
use cellgov_log::{memory_dump, message};

const SIZE: u64 = 0x1_0000;
/// `mcrxr cr5`, which the PPU refuses as illegal.
const WORD: u32 = 0x7E80_0400;
const PC: u64 = 0x2000;
const TEXT: u64 = 0x3000;
const HEX: u64 = 0x4000;
/// The stack pointer. Its back chain points below it.
const STACK: u64 = SIZE + 0x1000;

fn runtime() -> Runtime {
    let mut mem = GuestMemory::new(2 * SIZE as usize);
    let mut put = |at: u64, bytes: &[u8]| {
        let range = ByteRange::new(GuestAddr::new(at), bytes.len() as u64).expect("a range");
        mem.apply_commit(range, bytes).expect("mapped");
    };
    put(PC, &WORD.to_be_bytes());
    put(TEXT, b"key \"7\" of\0");
    put(HEX, &[0xab; 20]);
    put(STACK, &[0, 0, 0, 0, 0, 0, 0, 0x18]);
    Runtime::new(mem, Budget::new(1), 100)
}

/// The step of a fault at [`PC`] with a pointer to text in r3, a pointer to
/// other bytes in r4 and [`STACK`] in r1.
fn faulted_step() -> (ExecutionStepResult, FaultKind) {
    let fault = PpuFault::illegal("mcrxr");
    let mut diag = LocalDiagnostics::with_pc(PC);
    fault.annotate(PC, &mut diag);
    let mut gprs = [0; 32];
    (gprs[1], gprs[3], gprs[4]) = (STACK, TEXT, HEX);
    diag.fault_regs = Some(FaultRegisterDump {
        gprs,
        lr: 0,
        ctr: 0,
        xer: 0,
        cr: 0,
    });
    let kind = FaultKind::Guest(fault.guest_code());
    let result = ExecutionStepResult {
        yield_reason: YieldReason::Fault,
        consumed_cost: InstructionCost::new(0),
        local_diagnostics: diag,
        fault: Some(kind),
        syscall_args: None,
    };
    (result, kind)
}

#[derive(Default)]
struct Lines(RefCell<Vec<String>>);

impl BootSink for Lines {
    fn record(&self, _stream: Stream, record: &Record) {
        self.0.borrow_mut().push(message(&record.event));
    }
    fn guest_text(&self, _stream: GuestStream, _bytes: &[u8]) {}
}

/// Checks that `report` has each of `parts`, which are whole lines.
fn check(report: &str, parts: &[String]) {
    let report = format!("\n{report}\n");
    for part in parts {
        assert!(
            report.contains(&format!("\n{part}\n")),
            "{part:?}:\n{report}"
        );
    }
}

#[test]
fn a_fault_report_marks_each_dump_that_it_shows() {
    let rt = runtime();
    let (result, kind) = faulted_step();
    let mut ring = PcRing::new();
    ring.push((AddressSpaceId::BOOT, PC));
    let ranges = [(HEX, 20), (2 * SIZE - 2, 4)];
    let report = format_fault(&rt, UnitId::new(0), &result, &kind, 7, &ring, &ranges);
    let ab = |count: usize| vec!["ab"; count].join(" ");
    let pointer = |shown| format!("    [r4=0x0000000000004000 (flat)]: {shown} ");
    let rows = format!(
        "\n      +0x000 (0x0000000000004000): {}  |................|\
         \n      +0x010 (0x0000000000004010): {}{}  |....|",
        ab(16),
        ab(4),
        " ".repeat(36)
    );
    let parts = [
        "FAULT at step 7: PROGRAM_INTERRUPT illegal at SRR0=0x00002000 SRR1[43:47]=0b01000 \
         (raw=0x7e800400)"
            .to_owned(),
        format!(
            "    [r3=0x0000000000003000 (flat)]: {} (+54 non-printable bytes)",
            memory_dump(10, r#""key \"7\" of""#)
        ),
        pointer(memory_dump(16, &ab(16))),
        "    0x00002000  raw=0x7e800400  Mcrxr".to_owned(),
    ];
    check(&report, &parts);
    assert!(report.contains(&memory_dump(20, &rows)), "{report}");
    // The 128 bytes at the stack pointer are one dump too.
    let stack = (0..8).map(|row| {
        let first = if row == 0 { "18" } else { "00" };
        let zeros = |count: usize| vec!["00"; count].join(" ");
        let row = row * 16;
        format!("\n      +0x{row:03x}: {} {first} {}", zeros(7), zeros(8))
    });
    let stack: String = stack.collect();
    assert!(report.contains(&memory_dump(128, &stack)), "{report}");
}

#[test]
fn an_exit_report_and_a_trace_have_no_dump() {
    let tty = TtyCapture {
        fd: 0,
        raw_bytes: b"pass 7\r\n12345".to_vec(),
        call_pc: PC,
    };
    let exit = ProcessExitInfo {
        code: 0,
        call_pc: PC,
    };
    let report = format_process_exit(&exit, Some(&tty), 3);
    let parts = [
        "    70 61 73 73 20 37 0d 0a  31 32 33 34 35 ",
        "  decoded: \"pass 7..12345\"",
    ];
    check(&report, &parts.map(str::to_owned));

    // The tag of a write with no printable byte stays outside the text.
    let tty = TtyCapture {
        raw_bytes: vec![0x01, 0x02],
        ..tty
    };
    let report = format_process_exit(&exit, Some(&tty), 3);
    let parts = ["    01 02 ", "  decoded: \"..\" (all non-printable)"];
    check(&report, &parts.map(str::to_owned));

    let rt = runtime();
    let (mut result, _) = faulted_step();
    // The buffer starts four bytes before the end of memory.
    result.syscall_args = Some([TTY_WRITE, 0, 2 * SIZE - 4, 8, 0, 0, 0, 0, 0]);
    let lines = Lines::default();
    report_trace_line(&rt, UnitId::new(0), &result, 3, &lines);
    let parts = [
        "[   3] u0 PC=0x00002000  raw=0x7e800400  yr=Fault",
        "       -> tty (partial 4/8): ....",
    ];
    check(&lines.0.borrow().join("\n"), &parts.map(str::to_owned));
}

#[test]
fn a_commit_fault_shows_the_words_of_the_last_steps() {
    let rt = runtime();
    let mut ring = PcRing::new();
    ring.push((AddressSpaceId::BOOT, PC));
    let error = CommitError::PayloadLengthMismatch { effect_index: 0 };
    let report = format_commit_fault(&rt, &error, 7, UnitId::new(0), &ring);
    check(
        &report,
        &["    0x00002000  raw=0x7e800400  Mcrxr".to_owned()],
    );
}
