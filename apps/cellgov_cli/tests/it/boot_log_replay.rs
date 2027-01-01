//! Two identical boots from a synthetic store write identical logs, and a log
//! changes nothing in its boot.

use std::path::Path;

use cellgov_ps3_abi::lv2::syscall;
use cellgov_trace::{TraceReader, TraceRecord};

use super::boot_firmware_floor_warning::Store;
use super::boot_log::boot_log_messages::run_folders;
use super::boot_log::{caller_of_each_kind, printer, program, system_call, EBOOT, TEXT};
use super::boot_log_text::{prints_and_then, program_with, wait_forever};

#[path = "../common/boot_log_difference.rs"]
mod boot_log_difference;
use boot_log_difference::assert_same_logs;

/// `b .`: opcode 18 with a displacement of 0 [PPC-Book1 p:24 s:2.4.1].
const ENDLESS: u32 = 0x4800_0000;

/// A PPU executable that prints two lines and ends its process with code 0.
fn child() -> Vec<u8> {
    let code = |data_at: u32| {
        let write = |at| system_call(syscall::TTY_WRITE, &[0, data_at + at, 8, data_at + 16]);
        let exit = system_call(syscall::PROCESS_EXIT, &[0]);
        [write(0), write(8), exit].concat()
    };
    program_with(code, b"child 1\nchild 2\n\0\0\0\0")
}

/// A PPU executable that prints a line, starts the executable `child.self`
/// beside it, prints two more lines and then branches to itself.
fn parent() -> Vec<u8> {
    const LINES: &[u8; 36] = b"parent 1\n\0\0\0parent 2\n\0\0\0parent 3\n\0\0\0";
    const PATH: &[u8; 24] = b"/app_home/child.self\0\0\0\0";
    const BLOCK_BYTES: u32 = 40;
    let code = |data_at: u32| {
        let block = data_at + (LINES.len() + PATH.len()) as u32;
        let free = block + BLOCK_BYTES;
        let write = |at| system_call(syscall::TTY_WRITE, &[0, data_at + at, 9, free]);
        // The result, a priority, no flags, the block, and no more arguments.
        let arguments = [free, 1000, 0, block, BLOCK_BYTES, 0, 0, 0];
        let spawn = system_call(syscall::PROCESS_SPAWN, &arguments);
        [write(0), spawn, write(12), write(24), vec![ENDLESS]].concat()
    };
    let data_at = TEXT + 4 * code(TEXT).len() as u32;
    // The offset of the table, a free doubleword, and the table: the path, and
    // the ends of the arguments and of the environment.
    let path_at = u64::from(data_at) + LINES.len() as u64;
    let block = [16, 0, path_at, 0, 0].map(u64::to_be_bytes).concat();
    let data = [&LINES[..], PATH, &block, &[0; 4]].concat();
    program(&code(data_at), &data)
}

/// A boot that the tests repeat.
struct Row {
    name: &'static str,
    eboot: Vec<u8>,
    flags: &'static [&'static str],
    code: i32,
    /// Texts that `timeline.log` must have at the usual level.
    logged: &'static [&'static str],
}

fn rows() -> [Row; 6] {
    // Primary opcode 0 is no instruction of the PPU.
    let fault = |_| vec![0];
    [
        Row {
            name: "a normal end",
            eboot: printer(),
            flags: &[],
            code: 0,
            logged: &[": two\n", "exit 0, process exit, "],
        },
        Row {
            name: "a guest fault with a dump",
            eboot: prints_and_then(fault),
            flags: &["--dump-mem-fault", "0x10000:20"],
            code: 10,
            logged: &["bytes in memory.log>", "exit 10, guest fault, "],
        },
        Row {
            name: "the step cap",
            eboot: prints_and_then(|_| vec![ENDLESS]),
            flags: &[],
            code: 11,
            logged: &["exit 11, step cap, "],
        },
        Row {
            name: "a hang",
            eboot: prints_and_then(wait_forever),
            flags: &[],
            code: 10,
            logged: &["DEADLOCK after ", "sys_semaphore_wait (92)"],
        },
        Row {
            name: "calls that CellGov does not model",
            eboot: caller_of_each_kind(),
            flags: &[],
            code: 10,
            logged: &["ERROR lv2: Not modelled: ", "FATAL lv1: Not modelled: "],
        },
        Row {
            name: "text from two processes",
            eboot: parent(),
            flags: &[],
            code: 11,
            logged: &[
                "game, process 0x1000500: parent 3\n",
                "game, process 0x1000600: child 2\n",
            ],
        },
    ]
}

/// A store with the executable of `row`.
fn store_of(row: &Row) -> Store {
    let store = Store::new("boot_log_replay", None);
    let eboot = store.root.join(EBOOT);
    std::fs::write(&eboot, &row.eboot).expect("write the executable");
    std::fs::write(eboot.with_file_name("child.self"), child()).expect("write the child");
    store
}

/// Boots the store of `row` with `flags` too, up to a step cap. Returns the exit
/// code, stdout and stderr.
fn boot(store: &Store, row: &Row, flags: &[&str]) -> (i32, String, String) {
    let none = [("CELLGOV_NO_FIRMWARE_DIR", Path::new("1"))];
    let flags = [&["--max-steps", "4096"], row.flags, flags].concat();
    let boot = store.boot_in(&flags, &none);
    assert_eq!(boot.0, row.code, "{}: {}", row.name, boot.2);
    boot
}

#[test]
fn two_identical_boots_write_identical_logs_after_the_head() {
    for row in rows() {
        for (level, flags) in [
            ("INFO", &[][..]),
            ("TRACE", &["--trace", "--log-level", "trace"]),
        ] {
            let store = store_of(&row);
            for _ in 0..2 {
                boot(&store, &row, flags);
            }
            let runs = run_folders(&store.root.join("log"));
            let [first, second] = &runs[..] else {
                panic!("{}: {runs:?}", row.name);
            };
            let name = format!("{} at {level}", row.name);
            let timeline = std::fs::read_to_string(first.join("timeline.log")).expect("read");
            for text in row.logged {
                assert!(timeline.contains(text), "{name}: no {text:?}:\n{timeline}");
            }
            for detail in [" TRACE ", " DEBUG "] {
                let is_there = timeline.contains(detail);
                assert_eq!(is_there, level == "TRACE", "{name}:{detail}\n{timeline}");
            }
            assert_same_logs(&name, first, second);
        }
    }
}

#[test]
fn a_log_at_any_level_keeps_the_state_hashes_the_steps_and_the_exit_code() {
    let logs: [&[&str]; 7] = [
        &[],
        &["--log-level", "trace"],
        &["--log-level", "debug"],
        &["--log-level", "info"],
        &["--log-level", "warn"],
        &["--log-level", "error"],
        &["--log-level", "fatal"],
    ];
    for row in rows() {
        let name = row.name;
        let store = store_of(&row);
        let trace = store.root.join("run.state");
        let path = trace.display().to_string();
        let run = |log: &[&str]| {
            let flags = [&["--trace", "--save-state-trace", &path], log].concat();
            let streams = boot(&store, &row, &flags);
            let states = std::fs::read(&trace).expect("read the state trace");
            std::fs::remove_file(&trace).expect("remove the state trace");
            (streams, states)
        };
        let (streams, states) = run(&["--no-log"]);
        assert!(!store.root.join("log").exists(), "{name}: a log");
        assert!(streams.1.contains("\nsteps: "), "{name}: {}", streams.1);
        let hashes = TraceReader::new(&states)
            .map(|record| record.expect("a record"))
            .filter(|record| matches!(record, TraceRecord::StateHashCheckpoint { .. }));
        assert!(hashes.count() > 0, "{name}: no state hash");
        for (index, log) in logs.into_iter().enumerate() {
            let (logged_streams, logged_states) = run(log);
            let runs = run_folders(&store.root.join("log"));
            assert_eq!(runs.len(), index + 1, "{name}: {log:?}");
            assert_eq!(logged_streams, streams, "{name}: {log:?}");
            // The states are too large to print.
            assert!(logged_states == states, "{name}: {log:?}: the states");
        }
    }
}
