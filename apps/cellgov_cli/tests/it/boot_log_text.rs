//! What the log of a boot from a synthetic store has of the guest's text and
//! calls, for each way in which the boot ends.

use std::path::Path;

use cellgov_ps3_abi::lv2::sync::{SYS_SYNC_FIFO, SYS_SYNC_NOT_PROCESS_SHARED};
use cellgov_ps3_abi::lv2::syscall;

use super::boot_firmware_floor_warning::Store;
use super::boot_log::boot_log_messages::{messages, run_folders, take_end, take_guest_lines};
use super::boot_log::{program, system_call, EBOOT, TEXT};

/// A PPU executable whose code comes from `code`, which gets the address of
/// `data`.
pub(super) fn program_with(code: impl Fn(u32) -> Vec<u32>, data: &[u8]) -> Vec<u8> {
    let bytes = 4 * code(TEXT).len() as u32;
    program(&code(TEXT + bytes), data)
}

/// The text that the guest does not end with a line end.
const CUT: &[u8; 8] = b"cut off\0";

/// A PPU executable that prints [`CUT`] and then runs `end`, which gets the
/// address of 40 bytes: 4 free ones, 4 that receive the byte count of the
/// write, and the attributes of a semaphore.
pub(super) fn prints_and_then(end: impl Fn(u32) -> Vec<u32>) -> Vec<u8> {
    let attributes = [SYS_SYNC_FIFO, SYS_SYNC_NOT_PROCESS_SHARED];
    let attributes: Vec<u8> = attributes.iter().flat_map(|n| n.to_be_bytes()).collect();
    let data = [&CUT[..], &[0; 8], &attributes, &[0; 24]].concat();
    let code = |data_at: u32| {
        let free = data_at + CUT.len() as u32;
        let print = system_call(syscall::TTY_WRITE, &[0, data_at, 7, free + 4]);
        [print, end(free)].concat()
    };
    program_with(code, &data)
}

/// The code that waits forever: a semaphore with the count 0, and no other
/// thread.
pub(super) fn wait_forever(free: u32) -> Vec<u32> {
    let mut code = system_call(syscall::SEMAPHORE_CREATE, &[free, free + 8, 0, 1]);
    let mut wait = system_call(syscall::SEMAPHORE_WAIT, &[free, 0]);
    // [PPC-Book1 p:37 s:3.3.2] lwz D-form: r3 = the word at r3, the ID of the
    // semaphore. The first two words of `wait` put the address in r3.
    wait.insert(2, 0x8063_0000);
    code.extend(wait);
    code
}

#[test]
fn each_end_of_a_boot_keeps_the_line_that_the_guest_did_not_end() {
    // [PPC-Book1 p:26 s:2.4.2] sc SC-form: LEV 1, and r11 = 0x7fff.
    let hypercall = |_| vec![0x3960_7fff, 0x4400_0022];
    // Primary opcode 0 is no instruction of the PPU.
    let fault = |_| vec![0];
    let exit = |_| system_call(syscall::PROCESS_EXIT, &[0]);
    // [PPC-Book1 p:24 s:2.4.1] `b .`: opcode 18 with a displacement of 0.
    let endless = |_| vec![0x4800_0000];
    let store = Store::new("boot_log_text_ends", None);
    let refused = store.root.join("no folder").join("run.state");
    let refused = refused.display().to_string();
    let save: &[&str] = &["--save-state-trace", &refused];
    let rows: [(&str, Vec<u8>, &[&str], &str); 6] = [
        (
            "a normal end",
            prints_and_then(exit),
            &[],
            "exit 0, process exit, ",
        ),
        (
            "a fault",
            prints_and_then(fault),
            &[],
            "exit 10, guest fault, ",
        ),
        (
            "a refused hypercall",
            prints_and_then(hypercall),
            &[],
            "exit 10, guest fault, ",
        ),
        (
            "a hang",
            prints_and_then(wait_forever),
            &[],
            "exit 10, guest fault, ",
        ),
        (
            "the step cap",
            prints_and_then(endless),
            &[],
            "exit 11, step cap, ",
        ),
        ("an error", prints_and_then(exit), save, "exit 1, error"),
    ];
    for (row, eboot, flags, expected) in rows {
        std::fs::write(store.root.join(EBOOT), eboot).expect("write the executable");
        let flags = [flags, &["--max-steps", "4096"]].concat();
        let none = [("CELLGOV_NO_FIRMWARE_DIR", Path::new("1"))];
        let (_, stdout, stderr) = store.boot_in(&flags, &none);
        let run = run_folders(&store.root.join("log")).pop().expect("a run");
        let read = |name| std::fs::read_to_string(run.join(name)).expect("read a log");
        let timeline = read("timeline.log");
        let mut messages = messages(&timeline);
        let end = take_end(&mut messages);
        assert!(
            end.starts_with(expected),
            "{row}: {timeline}{stdout}{stderr}"
        );
        if row == "a hang" {
            assert!(stdout.contains("DEADLOCK"), "{stdout}");
        }
        assert_eq!(read("game.tty"), "cut off", "{row}");
        let lines = take_guest_lines(&mut messages);
        assert_eq!(
            lines,
            ["game, process 0x1000500: cut off"],
            "{row}: {timeline}"
        );
    }
}

#[test]
fn a_call_that_succeeds_thousands_of_times_is_only_in_the_log_when_it_fails() {
    const TIMES: u32 = 3000;
    const UNMAPPED: u32 = 0x7fff_0000;
    // The guest prints one byte in each round, and then text from no memory.
    let code = |data_at: u32| {
        // [PPC-Book1 p:51 s:3.3.8] addi D-form: r3 = TIMES.
        // [PPC-Book1 p:81 s:3.3.13] mtctr: SPR 9 = r3.
        let mut code = vec![14 << 26 | 3 << 21 | TIMES, 0x7c69_03a6];
        let round = system_call(syscall::TTY_WRITE, &[0, data_at, 1, data_at + 4]);
        let back = 4 * round.len() as u32;
        code.extend(round);
        // [PPC-Book1 p:153 s:B.2.2] bdnz: bc 16,0 to the start of the round.
        code.push(0x4200_0000 | back.wrapping_neg() & 0xfffc);
        let failed = [0, UNMAPPED, 8, data_at + 4];
        code.extend(system_call(syscall::TTY_WRITE, &failed));
        code.extend(system_call(syscall::PROCESS_EXIT, &[0]));
        code
    };
    let store = Store::new("boot_log_text_calls", None);
    let eboot = program_with(code, b"x\0\0\0\0\0\0\0");
    std::fs::write(store.root.join(EBOOT), eboot).expect("write the executable");
    let none = [("CELLGOV_NO_FIRMWARE_DIR", Path::new("1"))];
    let (exit, _, stderr) = store.boot_in(&["--max-steps", "1048576"], &none);
    assert_eq!(exit, 0, "{stderr}");
    let run = run_folders(&store.root.join("log")).pop().expect("a run");
    let read = |name| std::fs::read_to_string(run.join(name)).expect("read a log");
    assert_eq!(read("game.tty"), "x".repeat(TIMES as usize));
    let log = read("cellgov.log");
    let messages = messages(&log);
    let texts = messages.iter().map(|(_, text)| text.lines().next());
    let calls: Vec<&str> = texts
        .flatten()
        .filter(|text| text.contains("sys_tty_write"))
        .collect();
    let failed = "sys_tty_write: dropped 8 bytes at 0x7fff0000: ";
    assert!(
        matches!(calls[..], [call] if call.starts_with(failed)),
        "{log}"
    );
}
