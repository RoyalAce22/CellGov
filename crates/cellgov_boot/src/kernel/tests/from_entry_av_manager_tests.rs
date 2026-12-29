//! A run from the kernel's entry that sends commands to the AV manager.

use cellgov_ps3_abi::lv1::call::{GET_VIRTUAL_UART_PARAM, READ_VIRTUAL_UART, WRITE_VIRTUAL_UART};

use super::page_table::{hypercall, li, lis, mr, ori, send_r8, STOP_CALL};
use super::*;

/// The AV manager's port.
const PORT: u32 = 0;
/// The parameter that counts the bytes that the AV manager did not read
/// [OFW-4.93 lv1 a:0x2F382C-0x2F38C4].
const WAITING_BYTES: u32 = 6;
/// The high half of the real address of the commands, 0x2_0000.
const COMMANDS_HIGH: u32 = 0x2;
/// The high half of the real address of the replies, 0x3_0000.
const REPLIES_HIGH: u32 = 0x3;

/// `SET_ACP_PACKET` for HDMI output 0 with the packet types 1 and 5,
/// `VIDEO_INIT`, `AUDIO_INIT`, and `AV_INIT` with the event word
/// 0x8000_0003.
const COMMANDS: [u32; 29] = [
    0x0205_0028,
    0x0002_0004,
    0x0001_0000,
    0x0100_0000,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0x0205_0028,
    0x0002_0004,
    0x0005_0000,
    0x0500_0000,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0x0205_0004,
    0x0100_0001,
    0x0205_0004,
    0x0200_0001,
    0x0205_0008,
    0x0000_0001,
    0x8000_0003,
];

/// The five replies with status 0. The reply to `AV_INIT` has the body 0xFF
/// [OFW-4.93 lv1 a:0x43A98C-0x43A9BC] [OFW-4.93 lv1 a:0x445DE0-0x445E0C].
/// The replies to `SET_ACP_PACKET` wait for the HDMI controller, so they are
/// the last ones [OFW-4.93 lv1 a:0x43A750-0x43A75C].
const REPLIES: [u32; 16] = [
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
    0x0205_0008,
    0x8002_0004,
    0,
    0x0205_0008,
    0x8002_0004,
    0,
];

/// A supervisor program in real mode that:
/// 1. stores the commands;
/// 2. asks for the count of waiting bytes, and sends it to the console;
/// 3. sends the commands with one write, and the count of written bytes to
///    the console;
/// 4. asks for the count of waiting bytes again, and sends it to the
///    console;
/// 5. reads the port once, and sends the count and the bytes to the console.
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
    let waiting = (GET_VIRTUAL_UART_PARAM, li(4, WAITING_BYTES), 0);
    for (number, set_r4, size) in [
        waiting,
        (WRITE_VIRTUAL_UART, lis(4, COMMANDS_HIGH), bytes),
        waiting,
        (READ_VIRTUAL_UART, lis(4, REPLIES_HIGH), 0x100),
    ] {
        code.extend([li(3, PORT), set_r4, li(5, size)]);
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
fn a_kernel_program_reads_the_replies_to_five_commands_that_it_sent_in_one_write() {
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
    let counts = [0u64, 116, 0, 64];
    let mut expected: Vec<u8> = counts.into_iter().flat_map(u64::to_be_bytes).collect();
    expected.extend(REPLIES.into_iter().flat_map(u32::to_be_bytes));
    assert_eq!(run.console, expected);
}
