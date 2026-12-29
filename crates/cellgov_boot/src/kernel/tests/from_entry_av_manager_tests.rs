//! A run from the kernel's entry that sends commands to the AV manager.

use cellgov_ps3_abi::lv1::call::{READ_VIRTUAL_UART, WRITE_VIRTUAL_UART};

use super::page_table::{hypercall, li, lis, mr, ori, send_r8, STOP_CALL};
use super::*;

/// The AV manager's port.
const PORT: u32 = 0;
/// The high half of the real address of the commands, 0x2_0000.
const COMMANDS_HIGH: u32 = 0x2;
/// The high half of the real address of the replies, 0x3_0000.
const REPLIES_HIGH: u32 = 0x3;

/// `VIDEO_INIT`, `AUDIO_INIT`, and `AV_INIT` with the event word
/// 0x8000_0003.
const COMMANDS: [u32; 7] = [
    0x0205_0004,
    0x0100_0001,
    0x0205_0004,
    0x0200_0001,
    0x0205_0008,
    0x0000_0001,
    0x8000_0003,
];

/// The three replies with status 0. The last one has the body 0xFF
/// [OFW-4.93 lv1 a:0x43A98C-0x43A9BC] [OFW-4.93 lv1 a:0x445DE0-0x445E0C].
const REPLIES: [u32; 10] = [
    0x0205_0008,
    0x8100_0001,
    0,
    0x0205_0008,
    0x8200_0001,
    0,
    0x0205_000C,
    0x8000_0001,
    0,
    0xFF,
];

/// A supervisor program in real mode that:
/// 1. stores the commands and sends them with one write;
/// 2. sends the count of written bytes to the console;
/// 3. reads the port once, and sends the count and the bytes to the console.
fn program() -> Vec<u32> {
    let mut code = vec![lis(20, COMMANDS_HIGH), lis(21, REPLIES_HIGH)];
    for (offset, word) in (0u32..).step_by(4).zip(COMMANDS) {
        // stw r9, offset(r20)
        code.extend([
            lis(9, word >> 16),
            ori(9, 9, word & 0xFFFF),
            0x9000_0000 | (9 << 21) | (20 << 16) | offset,
        ]);
    }
    let bytes = COMMANDS.len() as u32 * 4;
    for (number, high, size) in [
        (WRITE_VIRTUAL_UART, COMMANDS_HIGH, bytes),
        (READ_VIRTUAL_UART, REPLIES_HIGH, 0x100),
    ] {
        code.extend([li(3, PORT), lis(4, high), li(5, size)]);
        code.extend(hypercall(number));
        code.push(mr(8, 4));
        code.extend(send_r8());
    }
    for offset in (0..REPLIES.len() as u32 * 4).step_by(8) {
        // ld r8, offset(r21)
        code.push(0xE800_0000 | (8 << 21) | (21 << 16) | offset);
        code.extend(send_r8());
    }
    code.extend(hypercall(STOP_CALL));
    code
}

#[test]
fn a_kernel_program_reads_the_replies_to_three_commands_that_it_sent_in_one_write() {
    let run = run_kernel_from_entry(&kernel_elf(&program()), "4.93", 10_000).unwrap();
    assert!(
        matches!(
            run.stop,
            KernelRunStop::Refused(HypercallRefusal::Unmodelled {
                number: STOP_CALL,
                ..
            })
        ),
        "the run stopped at {:?}",
        run.stop
    );
    let mut expected = 28u64.to_be_bytes().to_vec();
    expected.extend_from_slice(&40u64.to_be_bytes());
    expected.extend(REPLIES.into_iter().flat_map(u32::to_be_bytes));
    assert_eq!(run.console, expected);
}
