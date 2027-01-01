//! The calls of a module_start in the log, up to a hypercall that CellGov
//! refuses.

use std::cell::RefCell;
use std::rc::Rc;

use cellgov_core::{AddressSpaceId, Runtime};
use cellgov_diag::{Level, Record, Value};
use cellgov_event::UnitId;
use cellgov_log::RecentCalls;
use cellgov_lv2::PpuThreadAttrs;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::sprx::LoadedOpd;
use cellgov_time::Budget;

use super::{run_module_start_batch, ModuleStartEnv, PrxLoadInfo};
use crate::prx::TlsArea;
use crate::{BootSink, GuestStream, Stream};

/// The module_start entry point, and the floor of the mapped memory.
const ENTRY: u64 = 0x1_0000;
/// The base of the TLS area, clear of the entry.
const TLS: u64 = 0x2_0000;

/// Two system calls, the second with a number that LV2 does not know, and a
/// hypercall.
const CALLS: [u32; 6] = [
    0x3960_0001, // li r11, 1
    0x4400_0002, // sc
    0x3960_0384, // li r11, 900
    0x4400_0002, // sc
    0x3960_004A, // li r11, 74
    0x4400_0022, // sc 1
];

/// The stream, the level and the name of each call that a run reports, and the
/// number of rows of its summary of the gaps. Then the history of the run.
#[derive(Default)]
struct Calls(RefCell<Vec<(Stream, Level, String)>>, RecentCalls);

impl BootSink for Calls {
    fn record(&self, stream: Stream, record: &Record) {
        if record.event.name == "gaps" {
            let gaps = format!("{} gaps", record.event.rows.len());
            self.0.borrow_mut().push((stream, record.level, gaps));
            return;
        }
        if !record.event.name.starts_with("call") {
            return;
        }
        let Some(Value::Text(name)) = record.event.field("name") else {
            panic!("no name in {record:?}");
        };
        let call = (stream, record.level, name.to_string());
        self.0.borrow_mut().push(call);
    }
    fn guest_text(&self, _stream: GuestStream, _bytes: &[u8]) {}
    fn recent_calls(&self) -> Option<&RecentCalls> {
        Some(&self.1)
    }
}

#[test]
fn a_module_start_logs_each_call_once_and_its_error_names_the_refused_hypercall() {
    // No unit holds this id, so only the module_start unit runs.
    let owner = UnitId::new(7);
    let mut mem = GuestMemory::new(0x4_0000);
    for (word, addr) in CALLS.iter().zip((ENTRY..).step_by(4)) {
        let range = ByteRange::new(GuestAddr::new(addr), 4).unwrap();
        mem.apply_commit(range, &word.to_be_bytes()).unwrap();
    }
    mem.declare_code(ENTRY, 4 * CALLS.len() as u64);
    mem.unmap_below(ENTRY);
    mem.restrict_fetch();
    let mut rt = Runtime::new(mem, Budget::new(256), 1_000);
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
    let sink = Rc::new(Calls::default());
    let env = ModuleStartEnv {
        space: AddressSpaceId::BOOT,
        thread_owner: owner,
        pid: None,
        tls: TlsArea::above(TLS).expect("the TLS area is in range"),
        stack_pointer: 0x3_F000,
        break_pc: None,
        dump_mem_fault_ranges: Vec::new(),
        run_hle_stubbed: false,
        sink: sink.clone(),
        ppu_tap: None,
        profile_mode: false,
    };
    let opd = LoadedOpd {
        code: ENTRY,
        toc: ENTRY + 0x8000,
    };
    let module = PrxLoadInfo {
        name: "caller".to_string(),
        stem: "caller".to_string(),
        base: ENTRY,
        data_end: TLS,
        toc: opd.toc,
        relocs_applied: 0,
        module_start: Some(opd),
        module_stop: None,
    };
    let error =
        run_module_start_batch(&mut rt, &[module], &env).expect_err("the hypercall is refused");

    let expected = [
        (Stream::LogOnly, Level::Debug, "sys_process_getpid (1)"),
        (Stream::Warnings, Level::Error, "system call 900"),
        (
            Stream::LogOnly,
            Level::Fatal,
            "get_logical_partition_id (74)",
        ),
        // The error ends the run, so the summary comes before it.
        (Stream::Notes, Level::Info, "2 gaps"),
    ]
    .map(|(stream, level, name)| (stream, level, name.to_string()));
    assert_eq!(*sink.0.borrow(), expected);
    // Only the log has the record of the refused call, so the error names it.
    let error = error.to_string();
    let refused = "hypercall refused: get_logical_partition_id (74) from problem state of ";
    assert!(error.contains(refused), "{error}");

    let history = sink.1.text().expect("a history");
    let starts = [
        "recent calls:",
        "  lv2: sys_process_getpid (1) returned ",
        "  lv2: system call 900 returned ",
        "  lv1: get_logical_partition_id (74) did not return: ",
        "recent pcs:",
        "  unit 0: 0x10004 0x1000c",
    ];
    assert_eq!(history.lines().count(), starts.len(), "{history}");
    for (line, start) in history.lines().zip(starts) {
        assert!(line.starts_with(start), "{start:?} in {history}");
    }
}
