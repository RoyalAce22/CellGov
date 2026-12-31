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

/// The commands, in this order:
/// 1. `AVB_PARAM`, which comes before each other command that waits for the
///    HDMI controller;
/// 2. `SET_ACP_PACKET` for HDMI output 0 with the packet types 1 and 5;
/// 3. `AV_GET_MONITOR_INFO` for HDMI output 0 and AV multi output 0;
/// 4. `VIDEO_INIT`, `AUDIO_INIT`, and `AV_INIT` with the event word
///    0x8000_0003;
/// 5. `VIDEO_ROUTE`, `VIDEO_FORMAT`, `AUDIO_CTRL`, `AV_HDMI_MODE`,
///    `AV_VIDEO_YTRAPCONTROL` and `AV_GET_BKSV_LIST`;
/// 6. `AV_AUDIO_MUTE`, `AUDIO_MUTE`, `AUDIO_INACTIVE`, `AV_ADD_SIGNAL_CTL`,
///    `AV_SET_CGMS_WSS` and `AUDIO_ACTIVE`.
///
/// `AVB_PARAM` and the commands of item 6 have the words that the 4.93 shell
/// sends.
const COMMANDS: [u32; 104] = [
    0x0205_0054,
    0x0400_0001,
    0x0001_0000,
    0x0001_0000,
    0x0205_002C,
    0x0100_0002,
    0,
    0,
    5,
    0x2D0,
    0x1E0,
    0xC00,
    0,
    0,
    0,
    0,
    0x0205_0014,
    0x0001_0001,
    1,
    0,
    1,
    0,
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
    0x0205_0008,
    0x0000_0004,
    0x0000_0000,
    0x0205_0008,
    0x0000_0004,
    0x0010_0000,
    0x0205_0004,
    0x0100_0001,
    0x0205_0004,
    0x0200_0001,
    0x0205_0008,
    0x0000_0001,
    0x8000_0003,
    0x0205_0014,
    0x0100_0003,
    0,
    0,
    2,
    0,
    0x0205_0010,
    0x0100_0004,
    0,
    0,
    0,
    0x0205_0018,
    0x0200_0007,
    2,
    0,
    0,
    0,
    0,
    0x0205_0008,
    0x0004_0001,
    0xFF00_0000,
    0x0205_0008,
    0x0001_0004,
    0xFFFF_0000,
    0x0205_0008,
    0x0000_0005,
    0,
    0x0205_0008,
    0x0002_0002,
    1,
    0x0205_000C,
    0x0200_0003,
    0x2000_0000,
    0xFFFF_FFFF,
    0x0205_0008,
    0x0200_0005,
    0x0030_0403,
    0x0205_0008,
    0x0003_0001,
    0x0010_0000,
    0x0205_000C,
    0x0003_0003,
    0x0010_0000,
    0,
    0x0205_0008,
    0x0200_0004,
    0x0030_0403,
];

/// The replies. The reply to `VIDEO_ROUTE` has the status 15
/// [OFW-4.93 lv1 a:0x43D86C-0x43D8E8], and each other one has the status 0.
/// The reply to `AV_INIT` has the body 0xFF
/// [OFW-4.93 lv1 a:0x43A98C-0x43A9BC] [OFW-4.93 lv1 a:0x445DE0-0x445E0C].
///
/// The replies to these commands wait for the HDMI controller, so they are the
/// last ones:
/// - `AVB_PARAM` and `SET_ACP_PACKET`;
/// - `AV_GET_MONITOR_INFO` for the HDMI output;
/// - `AV_HDMI_MODE`, `AV_GET_BKSV_LIST` and `AV_AUDIO_MUTE`.
///
/// [OFW-4.93 lv1 a:0x43A750-0x43A75C] [OFW-4.93 lv1 a:0x4488AC-0x448908]
/// [OFW-4.93 lv1 a:0x445FC8-0x445FDC] [OFW-4.93 lv1 a:0x446FCC-0x447000]
/// [OFW-4.93 lv1 a:0x448D40-0x448D68] [OFW-4.93 lv1 a:0x43FA94-0x43FACC].
fn replies() -> Vec<u32> {
    let acp = [0x0205_0008, 0x8002_0004, 0];
    let mut words = vec![0x0205_00D8, 0x8000_0004, 0];
    words.extend(description(
        52,
        &[
            (0x00, 0x1000_0000),
            (0x08, 3),
            (0x1C, u32::MAX),
            (0x24, u32::MAX),
            (0x34, u32::MAX),
            (0x3C, 0x0101_0100),
            (0x54, 0x0001_0001),
            (0x58, 0x0102_7F07),
        ],
    ));
    words.extend([0x0205_0008, 0x8100_0001, 0]);
    words.extend([0x0205_0008, 0x8200_0001, 0]);
    words.extend([0x0205_000C, 0x8000_0001, 0, 0xFF]);
    words.extend([0x0205_0008, 0x8100_0003, 15]);
    words.extend([0x0205_0008, 0x8100_0004, 0]);
    words.extend([0x0205_0008, 0x8200_0007, 0]);
    words.extend([0x0205_0008, 0x8001_0004, 0]);
    words.extend([0x0205_0008, 0x8200_0003, 0]);
    words.extend([0x0205_0008, 0x8200_0005, 0]);
    words.extend([0x0205_0008, 0x8003_0001, 0]);
    words.extend([0x0205_0008, 0x8003_0003, 0]);
    words.extend([0x0205_0008, 0x8200_0004, 0]);
    words.extend([0x0205_0008, 0x8400_0001, 0]);
    words.extend(acp);
    words.extend(acp);
    words.extend([0x0205_00D4, 0x8000_0004, 0]);
    words.extend(description(
        51,
        &[
            (0x08, 1),
            (0x1C, 0x400F),
            (0x20, 0x4000),
            (0x3C, 0x0100_0000),
            (0x40, 0x028F_0152),
            (0x44, 0x0133_0266),
            (0x48, 0x009A_003D),
            (0x4C, 0x0140_0151),
            (0x50, 220),
            (0x54, 0x0001_0001),
            (0x58, 0x0102_7F07),
        ],
    ));
    words.extend([0x0205_0008, 0x8004_0001, 0]);
    words.extend([0x0205_0010, 0x8000_0005, 0, 0, 0]);
    words.extend([0x0205_0008, 0x8002_0002, 0]);
    words
}

/// A display description of `length` words, with each of `words` at its byte
/// offset and 0 in the other words
/// [OFW-4.93 lv1 a:0x447F98-0x448030] [OFW-4.93 lv1 a:0x4482EC-0x4483D8].
fn description(length: usize, words: &[(usize, u32)]) -> Vec<u32> {
    let mut description = vec![0; length];
    for &(offset, word) in words {
        description[offset / 4] = word;
    }
    description
}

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
        (READ_VIRTUAL_UART, lis(4, REPLIES_HIGH), 0x400),
    ] {
        code.extend([li(3, PORT), set_r4, li(5, size)]);
        code.extend(hypercall(number));
        code.push(mr(8, 4));
        code.extend(send_r8());
    }
    for offset in (0..replies().len() as u32 * 4).step_by(8) {
        // ld r8, offset(r21)
        code.push(0xE800_0000 | (8 << 21) | (21 << 16) | offset);
        code.extend(send_r8());
    }
    code.extend(hypercall(STOP_CALL));
    code
}

#[test]
fn a_kernel_program_reads_the_replies_to_twenty_commands_that_it_sent_in_one_write() {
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
    let counts = [0u64, 416, 0, 664];
    let mut expected: Vec<u8> = counts.into_iter().flat_map(u64::to_be_bytes).collect();
    expected.extend(replies().into_iter().flat_map(u32::to_be_bytes));
    assert_eq!(run.console, expected);
}
