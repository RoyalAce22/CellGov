use super::*;
use crate::answer::unmodelled;
use crate::group::interrupt::InterruptGroupState;
use crate::group::memory::region::MemoryState;
use crate::group::state::StateChange;
use crate::group::uart::write::write as write_virtual_uart;
use crate::group::uart::{ReceivedBytes, UartChange, UartState, VirtualUartPortParams};
use crate::{install_gpu_memory, HypercallAnswer, HypercallRefusal, VirtualUartShadowWrite};
use cellgov_event::UnitId;
use cellgov_mem::{
    ByteRange, GuestAddr, GuestMemory, PageSize, Region, StagedWrite, StagingMemory,
};
use cellgov_ps3_abi::hw::audio_output::AX_MCTRL;
use cellgov_ps3_abi::lv1::call::WRITE_VIRTUAL_UART;
use cellgov_ps3_abi::lv1::gpu::AUDIO_REGISTER_BASE;
use cellgov_ps3_abi::lv1::uart::{
    VirtualUartService, AV_HANDLED_COMMANDS, GAME_OS_AV_COMMANDS, GAME_OS_SERVICE_PORTS,
};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's write
/// [OFW-4.93 lv2_kernel a:0x8000000000016fd8].
const KERNEL_SC: u64 = 0x8000_0000_0001_6fd8;

/// The AV manager's port [OFW-4.93 lv1 a:0x4393B8-0x4393D4].
const PORT: u64 = 0;

/// The size of the port's receive buffer in the capture
/// `lv2_vuart_port_params`.
const RX_BUFFER: usize = 0x800;

/// A buffer address in the real mode region, away from its end.
const BUFFER: u64 = 0x0049_7940;

/// The 8-byte command `id`.
fn short(id: u32) -> Vec<u8> {
    [&[2, 5, 0, 4][..], &id.to_be_bytes()].concat()
}

/// The 12-byte command `id` with the word `word`.
fn with_word(id: u32, word: u32) -> Vec<u8> {
    [&[2, 5, 0, 8][..], &id.to_be_bytes(), &word.to_be_bytes()].concat()
}

/// The command `id` with the words `words` after its header.
fn with_words(id: u32, words: &[u32]) -> Vec<u8> {
    let length = 4 + 4 * words.len() as u8;
    let mut command = [&[2, 5, 0, length][..], &id.to_be_bytes()].concat();
    command.extend(words.iter().flat_map(|word| word.to_be_bytes()));
    command
}

/// The 44-byte command `SET_ACP_PACKET` with the packet type `kind` for the
/// AV port `port` [OFW-4.93 vsh/module/vsh.self a:0x5E0658-0x5E0694].
fn acp_packet(port: u8, kind: u8) -> Vec<u8> {
    let mut command = [&[2, 5, 0, 40][..], &0x0002_0004u32.to_be_bytes()].concat();
    command.extend([port, kind, 0, 0]);
    command.resize(44, 0xA5);
    command
}

/// The command `AV_GET_MONITOR_INFO` for the AV port `port`. The shell does
/// not set the last two bytes
/// [OFW-4.93 vsh/module/vsh.self a:0x5E3628-0x5E3640].
fn monitor_info(port: u16) -> Vec<u8> {
    with_word(4, u32::from(port) << 16 | 0xBEEF)
}

/// An `AVB_PARAM` command with one video part, whose output format is
/// `format`, and an AV part for each AV port and video mode of `outputs`. The
/// other words are those of the shell in a 4.93 boot.
fn av_param_command(format: u32, outputs: &[(u32, u32)]) -> Vec<u8> {
    let mut words = vec![0x0001_0000, (outputs.len() as u32) << 16];
    words.extend([0x0205_002C, 0x0100_0002, 0, 0, 5, 0x2D0, 0x1E0, 0xC00]);
    words.extend([format, 0, 0, 0]);
    for &(port, mode) in outputs {
        words.extend([0x0205_0014, 0x0001_0001, port << 16 | mode, 0, 1, 0]);
    }
    with_words(0x0400_0001, &words)
}

/// A display description of `length` bytes that holds each word at its
/// offset, and 0 in the other bytes.
fn description(length: usize, words: &[(usize, u32)]) -> Vec<u8> {
    let mut bytes = vec![0; length];
    for &(offset, word) in words {
        bytes[offset..offset + 4].copy_from_slice(&word.to_be_bytes());
    }
    bytes
}

/// A reply: the header that holds the reply's length, the marked id, the
/// status and the body [OFW-4.93 lv1 a:0x43A98C-0x43A9BC].
fn reply(id: u32, status: u8, body: &[u8]) -> Vec<u8> {
    let length = 8 + body.len() as u8;
    let marked = (id | 1 << 31).to_be_bytes();
    [&[2, 5, 0, length][..], &marked, &[0, 0, 0, status], body].concat()
}

/// Three commands in one write.
fn first_send() -> Vec<u8> {
    [
        short(0x0100_0001),
        short(0x0200_0001),
        with_word(1, 0x8000_0003),
    ]
    .concat()
}

/// The replies to [`first_send`]. The body of the last one is 0xFF, because
/// bit 8 of the served `sys.hw.config` is 0
/// [OFW-4.93 lv1 a:0x450710-0x450734].
fn first_replies() -> Vec<u8> {
    [
        reply(0x0100_0001, 0, &[]),
        reply(0x0200_0001, 0, &[]),
        reply(1, 0, &[0, 0, 0, 0xFF]),
    ]
    .concat()
}

/// A real mode storage of 8 MB with `bytes` at [`BUFFER`].
fn storage(bytes: &[u8]) -> GuestMemory {
    let mut storage = GuestMemory::from_regions(vec![Region::new(
        0,
        0x80_0000,
        "real mode",
        PageSize::Page64K,
    )])
    .expect("one region");
    let range = ByteRange::new(GuestAddr::new(BUFFER), bytes.len() as u64).expect("a range");
    storage.apply_commit(range, bytes).expect("held");
    storage
}

fn write_in(uart: &UartState, storage: &GuestMemory, size: usize) -> HypercallDisposition {
    let mut inputs = [0; 8];
    inputs[..3].copy_from_slice(&[PORT, BUFFER, size as u64]);
    let request = HypercallRequest {
        unit: UnitId::new(1),
        number: WRITE_VIRTUAL_UART,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(27_683),
        time_base: 0,
    };
    write_virtual_uart(
        &request,
        &WriteInput {
            firmware: Some("4.93"),
            memory: &MemoryState::default(),
            uart,
            interrupt: &InterruptGroupState::default(),
            storage,
            identity: &crate::identity::SYNTHETIC_CONSOLE_IDENTITY,
        },
    )
}

/// The state with `received` in the port's receive buffer.
fn holding(received: &[u8]) -> UartState {
    let mut uart = UartState::default();
    uart.apply(UartChange::ReceiveBufferSet(ReceivedBytes {
        port: PORT,
        bytes: received.to_vec(),
    }));
    uart
}

/// The answer to a write of `bytes` with an empty receive buffer.
fn first_write(bytes: &[u8]) -> HypercallDisposition {
    write_in(&UartState::default(), &storage(bytes), bytes.len())
}

/// The answer to a write of `written` bytes that queues `replies` after
/// `held`.
fn queued(written: usize, held: &[u8], replies: Vec<u8>) -> HypercallAnswer {
    let mut answer = received(written, [held, &replies].concat());
    if !replies.is_empty() {
        answer.push_change(UartChange::AvRepliesWritten(replies));
    }
    answer
}

/// The part of the answer that comes before the change to the AV manager's
/// reply buffer.
fn received(written: usize, bytes: Vec<u8>) -> HypercallAnswer {
    let mut answer = HypercallAnswer::lv1_status(0, [written as u64]);
    answer.push_change(UartChange::RequestBytesSent(crate::PendingRequest::empty(
        PORT,
    )));
    answer.push_change(UartChange::ReceiveBufferSet(ReceivedBytes {
        port: PORT,
        bytes,
    }));
    answer
}

/// Asserts that a write of `command` queues the bytes of `replies`.
fn assert_replies(command: &[u8], replies: Vec<u8>) {
    assert_eq!(
        first_write(command),
        HypercallDisposition::Answered(queued(command.len(), &[], replies)),
        "{command:02x?}"
    );
}

fn refused(what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: WRITE_VIRTUAL_UART,
        unit: UnitId::new(1),
        pc: KERNEL_SC,
        what: unmodelled(what),
    })
}

#[test]
fn each_write_queues_the_replies_that_lv1_gives_for_its_commands_in_order() {
    let version_3 = [&[2, 4, 0, 4][..], &0x0001_0002u32.to_be_bytes()].concat();
    let length_fffc = |minor: u8| vec![2, minor, 0xFF, 0xFC, 0, 0, 0, 3];
    let long_audio_init = with_word(0x0200_0001, 0);
    let unhandled = short(0x0003_0002);
    let hdmi_words = [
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
    ];
    let hdmi = description(204, &hdmi_words);
    // [OFW-4.93 lv1 a:0x447F98-0x448030]
    let multi_words = [
        (0x00, 0x1000_0000),
        (0x08, 3),
        (0x1C, u32::MAX),
        (0x24, u32::MAX),
        (0x34, u32::MAX),
        (0x3C, 0x0101_0100),
        (0x54, 0x0001_0001),
        (0x58, 0x0102_7F07),
    ];
    let multi = description(208, &multi_words);
    // An `AVB_PARAM` whose parts go past its own length of 16 bytes. The
    // bytes of its AV part read as a command with no handler, and those of
    // its audio part as a command of another version.
    let mut past_its_length = with_words(
        0x0400_0001,
        &[
            0,
            0x0001_0001,
            0x0205_0014,
            0x0001_0001,
            1,
            0,
            1,
            0,
            0x0204_FFD4,
            0,
        ],
    );
    past_its_length[3] = 12;
    let cases = [
        (first_send(), first_replies()),
        // The body depends on bit 31 of the event word
        // [OFW-4.93 lv1 a:0x445DB4-0x445DE0].
        (with_word(1, 3), reply(1, 0, &[])),
        // One HDMI output, one AV multi output, one S/PDIF output and CEC, as
        // a CECH-2000 console has them.
        (short(3), reply(3, 0, &[0, 1, 0, 1, 0, 1, 0, 1])),
        // Only the command for the HDMI output waits
        // [OFW-4.93 lv1 a:0x4488AC-0x448908].
        (
            [monitor_info(0), short(0x0100_0001)].concat(),
            [reply(0x0100_0001, 0, &[]), reply(4, 0, &hdmi)].concat(),
        ),
        (
            [monitor_info(0x10), short(0x0100_0001)].concat(),
            [reply(4, 0, &multi), reply(0x0100_0001, 0, &[])].concat(),
        ),
        // [OFW-4.93 lv1 a:0x4488D8-0x4488EC]
        (monitor_info(2), reply(4, 4, &[])),
        (monitor_info(0x11), reply(4, 4, &[])),
        (monitor_info(0x110), reply(4, 4, &[])),
        // The length check comes before the check of a port or of a mode
        // [OFW-4.93 lv1 a:0x439954-0x43996C].
        (short(4), reply(4, 10, &[])),
        (short(5), reply(5, 10, &[])),
        (short(0x0004_0001), reply(1, 10, &[])),
        // The reply for another port does not wait
        // [OFW-4.93 lv1 a:0x4488D8-0x4488EC] [OFW-4.93 lv1 a:0x446FCC-0x446FE4].
        (
            [
                monitor_info(2),
                with_word(5, 0x0002_0000),
                short(0x0100_0001),
            ]
            .concat(),
            [
                reply(4, 4, &[]),
                reply(5, 4, &[]),
                reply(0x0100_0001, 0, &[]),
            ]
            .concat(),
        ),
        // A list with no vector has 8 bytes, and its reply waits for the HDMI
        // controller [OFW-4.93 lv1 a:0x446FE8-0x447048].
        (
            [with_word(5, 0), short(0x0100_0001)].concat(),
            [reply(0x0100_0001, 0, &[]), reply(5, 0, &[0; 8])].concat(),
        ),
        // [OFW-4.93 lv1 a:0x446FCC-0x446FE4]
        (with_word(5, 0x0002_0000), reply(5, 4, &[])),
        (with_word(5, 0x0010_0000), reply(5, 4, &[])),
        (with_word(6, 0x3F), reply(6, 0, &[])),
        (short(0x000A_0002), reply(0x000A_0002, 0, &[0, 0, 0, 1])),
        (short(0x0100_0006), reply(0x0100_0006, 0, &[0; 4])),
        (acp_packet(0, 5), reply(0x0002_0004, 0, &[])),
        // Only the video modes 0 and 5 wait
        // [OFW-4.93 lv1 a:0x444580-0x4445B4].
        (
            with_word(0x0001_0004, 0xFFFF_0000),
            reply(0x0001_0004, 0, &[]),
        ),
        (
            with_word(0x0001_0004, 0x0004_0001),
            reply(0x0001_0004, 0, &[]),
        ),
        // The mode of `PS3_LPAR` is not 3
        // [OFW-4.93 lv1 a:0x43D86C-0x43D8E8].
        (
            with_words(0x0100_0003, &[0, 0, 2, 0]),
            reply(0x0100_0003, 15, &[]),
        ),
        // The head, the format and the order have the limits 1, 16 and 1
        // [OFW-4.93 lv1 a:0x457888-0x4578A4] [OFW-4.93 lv1 a:0x45765C-0x457674].
        (
            with_words(0x0100_0004, &[1, 16, 0xFFFF_0001]),
            reply(0x0100_0004, 0, &[]),
        ),
        (
            with_words(0x0100_0004, &[2, 0, 0]),
            reply(0x0100_0004, 14, &[]),
        ),
        (
            with_words(0x0100_0004, &[0, 17, 0]),
            reply(0x0100_0004, 14, &[]),
        ),
        (
            with_words(0x0100_0004, &[0, 0, 2]),
            reply(0x0100_0004, 14, &[]),
        ),
        // [OFW-4.93 lv1 a:0x436B94-0x436BE4]
        (
            with_words(0x0200_0007, &[3, u32::MAX, 0, 0, 0]),
            reply(0x0200_0007, 0, &[]),
        ),
        // The mute of an output waits for the HDMI controller, but not the
        // one of the second AV multi output [OFW-4.93 lv1 a:0x448C5C-0x448C74]
        // [OFW-4.93 lv1 a:0x448D40-0x448D68].
        (
            [
                with_word(0x0002_0002, 1),
                with_word(0x0002_0002, 0x0010_0000),
                with_word(0x0002_0002, 0x0011_0001),
                short(0x0100_0001),
            ]
            .concat(),
            [
                reply(0x0002_0002, 4, &[]),
                reply(0x0100_0001, 0, &[]),
                reply(0x0002_0002, 0, &[]),
                reply(0x0002_0002, 0, &[]),
            ]
            .concat(),
        ),
        (short(0x0002_0002), reply(2, 10, &[])),
        // Both signal commands take only the first AV multi output
        // [OFW-4.93 lv1 a:0x445580-0x4455B4] [OFW-4.93 lv1 a:0x446754-0x4467A0].
        (
            with_word(0x0003_0001, 0x0010_0003),
            reply(0x0003_0001, 0, &[]),
        ),
        (with_word(0x0003_0001, 3), reply(0x0003_0001, 4, &[])),
        (
            with_words(0x0003_0003, &[0x0010_0000, 0]),
            reply(0x0003_0003, 0, &[]),
        ),
        (
            with_words(0x0003_0003, &[0x0011_0000, 0]),
            reply(0x0003_0003, 4, &[]),
        ),
        (with_word(0x0003_0003, 0x0010_0000), reply(3, 10, &[])),
        // [OFW-4.93 lv1 a:0x43AB58-0x43AB64]
        (short(0x0200_0004), reply(4, 10, &[])),
        (short(0x0200_0005), reply(5, 10, &[])),
        // The parts for the declared outputs go to the HDMI controller, so
        // the reply waits [OFW-4.93 lv1 a:0x43FA94-0x43FACC].
        (
            [av_param_command(0, &[(0, 1)]), short(0x0100_0001)].concat(),
            [reply(0x0100_0001, 0, &[]), reply(0x0400_0001, 0, &[])].concat(),
        ),
        (
            [
                av_param_command(0, &[(0x10, 0), (0, 0x12)]),
                short(0x0100_0001),
            ]
            .concat(),
            [reply(0x0100_0001, 0, &[]), reply(0x0400_0001, 0, &[])].concat(),
        ),
        // A port or a video mode that is not valid
        // [OFW-4.93 lv1 a:0x43F6B0-0x43F6C4].
        (
            [av_param_command(0, &[(0, 0x18)]), short(0x0100_0001)].concat(),
            [reply(0x0400_0001, 16, &[]), reply(0x0100_0001, 0, &[])].concat(),
        ),
        // The length covers the counts and each part
        // [OFW-4.93 lv1 a:0x43EAAC-0x43EB98].
        (
            with_words(0x0400_0001, &[0x0000_0000, 0, 0]),
            reply(1, 10, &[]),
        ),
        // The low halfword of the length of these parts is 0, so lv1 does not
        // check it [OFW-4.93 lv1 a:0x439954-0x43996C].
        (
            with_words(
                0x0400_0001,
                &[
                    0,
                    0x0001_0001,
                    0x0205_0014,
                    0x0001_0001,
                    1,
                    0,
                    1,
                    0,
                    0x0205_FFD4,
                ],
            ),
            reply(0x0400_0001, 0, &[]),
        ),
        // The AV manager takes the parts from the bytes that it read, also
        // past the length of the command [OFW-4.93 lv1 a:0x43EAAC-0x43EB98].
        (
            past_its_length,
            [reply(0, 3, &[]), reply(0x0400_0001, 0, &[])].concat(),
        ),
        // The reply to `AV_HDMI_MODE` waits for the HDMI controller
        // [OFW-4.93 lv1 a:0x445FC8-0x445FDC].
        (
            [with_word(0x0004_0001, 0xFF00_0000), short(0x0100_0001)].concat(),
            [reply(0x0100_0001, 0, &[]), reply(0x0004_0001, 0, &[])].concat(),
        ),
        // The reply waits for the HDMI controller, so it comes after the
        // replies to the later commands [OFW-4.93 lv1 a:0x43A750-0x43A75C]
        // [OFW-4.93 lv1 a:0x43A7E4-0x43A804].
        (
            [acp_packet(0, 1), short(0x0100_0001), short(0x0002_0004)].concat(),
            [
                reply(0x0100_0001, 0, &[]),
                reply(4, 10, &[]),
                reply(0x0002_0004, 0, &[]),
            ]
            .concat(),
        ),
        (
            [acp_packet(0, 1), length_fffc(5)].concat(),
            [reply(0xDEAD, 11, &[]), reply(0x0002_0004, 0, &[])].concat(),
        ),
        (
            [acp_packet(0, 1), version_3.clone()].concat(),
            [reply(2, 3, &[]), reply(0x0002_0004, 0, &[])].concat(),
        ),
        (
            acp_packet(0, 1).repeat(7),
            reply(0x0002_0004, 0, &[]).repeat(7),
        ),
        // A wrong version ends the read, and its reply holds only the low
        // halfword of the id [OFW-4.93 lv1 a:0x43A604-0x43A62C].
        (
            [short(3), version_3, short(3)].concat(),
            [reply(3, 0, &[0, 1, 0, 1, 0, 1, 0, 1]), reply(2, 3, &[])].concat(),
        ),
        // lv1 does not compare the length of a command with the bytes that it
        // read, so a wrong version gets its reply when the command is not
        // complete [OFW-4.93 lv1 a:0x43A5BC-0x43A5DC]
        // [OFW-4.93 lv1 a:0x43A604-0x43A62C].
        (vec![2, 4, 0, 8, 0, 1, 0, 2], reply(2, 3, &[])),
        // That reply holds the low halfword of the id
        // [OFW-4.93 lv1 a:0x43A614-0x43A61C].
        (vec![2, 4, 0, 4, 0, 1, 0xAB, 0xCD], reply(0xABCD, 3, &[])),
        // The length 0xFFFC ends the read before the version check
        // [OFW-4.93 lv1 a:0x43A5BC-0x43A5F0].
        (
            [short(0x0100_0001), length_fffc(5), short(3)].concat(),
            [reply(0x0100_0001, 0, &[]), reply(0xDEAD, 11, &[])].concat(),
        ),
        (length_fffc(4), reply(0xDEAD, 11, &[])),
        // A wrong length does not end the read
        // [OFW-4.93 lv1 a:0x43A780-0x43A79C].
        (
            [long_audio_init, short(0x0100_0001)].concat(),
            [reply(1, 10, &[]), reply(0x0100_0001, 0, &[])].concat(),
        ),
        // A command with no handler gets no reply
        // [OFW-4.93 lv1 a:0x43A84C-0x43A85C].
        (
            [unhandled.clone(), short(0x0100_0001)].concat(),
            reply(0x0100_0001, 0, &[]),
        ),
        (unhandled, Vec::new()),
    ];
    for (command, replies) in cases {
        assert_replies(&command, replies);
    }
}

#[test]
fn the_bytes_that_the_av_manager_does_not_set_are_those_that_earlier_replies_left() {
    // [OFW-4.93 lv1 a:0x4471CC-0x4471E8] [OFW-4.93 lv1 a:0x439B9C-0x439BC8]
    let mut uart = UartState::default();
    let init = with_word(1, 0x8000_0003);
    for (send, tails) in [
        (monitor_info(0x10).repeat(2), &[(216, 0), (436, 0)][..]),
        (
            [init.clone(), monitor_info(0x10)].concat(),
            &[(232, 0x1000_0000)],
        ),
        // The reply to the first command waits for the HDMI controller, so it
        // starts at 324 [OFW-4.93 lv1 a:0x43A374-0x43A420].
        (
            [
                monitor_info(0),
                short(0x0100_0001).repeat(6),
                init.repeat(2),
                monitor_info(0x10),
            ]
            .concat(),
            &[(320, 0x0102_7F07)],
        ),
        // These are the bytes at +64 of that reply's description.
        (
            [
                short(0x0100_0001).repeat(6),
                init.repeat(7),
                monitor_info(0x10),
            ]
            .concat(),
            &[(400, 0x028F_0152)],
        ),
        // The two bytes after the port of a list of vectors
        // [OFW-4.93 lv1 a:0x446D70-0x446E08] [OFW-4.93 lv1 a:0x446FC0-0x447048].
        (short(3), &[(12, 0x0001_0001)]),
        (with_word(5, 0), &[(12, 0x0000_0001)]),
        // The reply to the first command starts at 12, where the third reply
        // to `VIDEO_INIT` left its version and its length at 24.
        (
            [with_word(5, 0), short(0x0100_0001)].concat(),
            &[(24, 0x0000_0008)],
        ),
    ] {
        let answer = match write_in(&uart, &storage(&send), send.len()) {
            HypercallDisposition::Answered(answer) => answer,
            other => panic!("{other:?}"),
        };
        let mut replies = None;
        for change in answer.changes {
            if let StateChange::Uart(change) = change {
                if let UartChange::AvRepliesWritten(bytes) = change.as_ref() {
                    replies = Some(bytes.clone());
                }
                uart.apply(*change);
            }
        }
        let replies = replies.expect("a batch of replies");
        for &(offset, word) in tails {
            assert_eq!(
                replies[offset..offset + 4],
                u32::to_be_bytes(word),
                "{send:02x?} at {offset}"
            );
        }
    }
}

#[test]
fn each_command_that_the_av_manager_handles_is_answered_or_refused_by_its_number() {
    let mut answered = 0;
    for &id in AV_HANDLED_COMMANDS {
        if GAME_OS_AV_COMMANDS.iter().any(|row| row.command == id) {
            answered += 1;
            assert_eq!(unanswered(id), None, "{id:#010x}");
            continue;
        }
        let refusal = unanswered(id).unwrap_or_else(|| panic!("no refusal names {id:#010x}"));
        assert_eq!(
            refusal,
            format!("the reply of the AV manager to command 0x{id:08X}")
        );
        let send = [short(0x0100_0001), short(id)].concat();
        assert_eq!(first_write(&send), refused(refusal), "{id:#010x}");
    }
    assert_eq!(answered, GAME_OS_AV_COMMANDS.len());
    // The AV manager gives no class to any other id, and drops its command
    // [OFW-4.93 lv1 a:0x43F1A0-0x43F594].
    let unhandled = (0..=0x500u32)
        .flat_map(|group| (0..=0x20).map(move |number| group << 16 | number))
        .filter(|id| !AV_HANDLED_COMMANDS.contains(id));
    for id in unhandled {
        assert_eq!(unanswered(id), None, "{id:#010x}");
    }
    let mut av_managers = 0;
    for port in GAME_OS_SERVICE_PORTS {
        if port.service != VirtualUartService::AvManager {
            continue;
        }
        av_managers += 1;
        let firmware = port.firmware;
        assert!(
            hw_config(firmware).is_some(),
            "{firmware} has an AV manager port and no sys.hw.config, so each write to the port \
             is a refusal"
        );
        for &id in AV_HANDLED_COMMANDS {
            assert!(
                game_os_av_command(firmware, id).is_some() || unanswered(id).is_some(),
                "a write at {firmware} drops command {id:#010x} with no reply and no refusal"
            );
        }
    }
    assert_ne!(av_managers, 0, "no firmware has an AV manager port");
    // No source gives the node at 4.92.
    assert_eq!(hw_config("4.92"), None);
}

#[test]
fn a_write_past_what_the_av_manager_reads_or_the_declared_controller_takes_is_a_refusal() {
    let send = first_send();
    for size in [1, 7, 9, 17, send.len() - 1] {
        assert_eq!(
            first_write(&send[..size]),
            refused(SPLIT_REFUSAL),
            "{size} bytes"
        );
    }
    // A read of 2048 bytes makes the AV manager read again
    // [OFW-4.93 lv1 a:0x439C2C-0x439C64].
    let unhandled = short(0x0003_0002).repeat(RX_BUFFER / 8);
    assert_eq!(first_write(&unhandled), refused(READ_REFUSAL));
    // The eighth waiting command sets the count of the AV manager to 0
    // [OFW-4.93 lv1 a:0x43A9E0-0x43A9FC].
    let waiting = acp_packet(0, 1).repeat(8);
    assert_eq!(first_write(&waiting), refused(WAITING_REFUSAL));
    // Both commands that wait use the same count
    // [OFW-4.93 lv1 a:0x448140-0x448148] [OFW-4.93 lv1 a:0x446150-0x44615C].
    let both = [acp_packet(0, 1).repeat(7), monitor_info(0)].concat();
    assert_eq!(first_write(&both), refused(WAITING_REFUSAL));
    // [OFW-4.93 lv1 a:0x446F1C-0x446F28]
    let lists = [acp_packet(0, 1).repeat(7), with_word(5, 0)].concat();
    assert_eq!(first_write(&lists), refused(WAITING_REFUSAL));
    assert_eq!(first_write(&monitor_info(1)), refused(MONITOR_PORT_REFUSAL));
    for port in [1, 2, 0x10, 0xFF] {
        assert_eq!(
            first_write(&acp_packet(port, 1)),
            refused(ACP_PORT_REFUSAL),
            "port {port:#x}"
        );
    }
    for (id, word, refusal) in [
        // [OFW-4.93 lv1 a:0x446FCC-0x447000]
        (5, 0x0001_0000, BKSV_PORT_REFUSAL),
        // [OFW-4.93 lv1 a:0x444588-0x44459C]
        (0x0001_0004, 0x0000_0001, YTRAP_REFUSAL),
        (0x0001_0004, 0x0005_0000, YTRAP_REFUSAL),
        // [OFW-4.93 lv1 a:0x445FC8-0x445FDC]
        (0x0004_0001, 0, HDMI_MODE_REFUSAL),
        (0x0004_0001, 0x80FF_FFFF, HDMI_MODE_REFUSAL),
        // [OFW-4.93 lv1 a:0x448D40-0x448D58]
        (0x0002_0002, 0x0001_0001, MUTE_PORT_REFUSAL),
        (0x0002_0002, 0x0020_0001, MUTE_PORT_REFUSAL),
        // [OFW-4.93 lv1 a:0x436D28]
        (0x0200_0003, 0x2000_0000, SPLIT_REFUSAL),
    ] {
        assert_eq!(
            first_write(&with_word(id, word)),
            refused(refusal),
            "{id:#x} {word:#x}"
        );
    }
    for (command, refusal) in [
        (with_words(0x0400_0001, &[0, 0]), PARAM_NO_AV_PART_REFUSAL),
        // [OFW-4.93 lv1 a:0x43F754-0x43F784]
        (
            with_words(
                0x0400_0001,
                &[
                    0x0001_0000,
                    0x0001_0000,
                    0x0204_0004,
                    0x0100_0002,
                    0x0205_0014,
                    0x0001_0001,
                    0,
                    0,
                    1,
                    0,
                ],
            ),
            PARAM_CHANGED_BYTES_REFUSAL,
        ),
        (av_param_command(1, &[(0, 1)]), PARAM_FORMAT_REFUSAL),
        (av_param_command(0, &[(1, 1)]), PARAM_PORT_REFUSAL),
        (with_word(0x0400_0001, 0x0001_0000), SPLIT_REFUSAL),
        // The length is right, and the AV part ends before its port.
        (
            with_words(0x0400_0001, &[0, 0x0001_0000, 0x0205_0000]),
            SPLIT_REFUSAL,
        ),
        // [OFW-4.93 lv1 a:0x43DFB0-0x43E060]
        (
            av_param_command(0, &[(0, 0x13)]),
            PARAM_LATER_MESSAGES_REFUSAL,
        ),
        // The AV manager drops the answer for the first command
        // [OFW-4.93 lv1 a:0x4380C8-0x438164].
        (
            [with_word(0x0002_0002, 1), av_param_command(0, &[(0, 1)])].concat(),
            PARAM_AFTER_WAITING_REFUSAL,
        ),
        (
            av_param_command(0, &[(0, 1)]).repeat(2),
            PARAM_AFTER_WAITING_REFUSAL,
        ),
        // The video part still makes the AV manager drop that answer, when
        // the AV part is not valid [OFW-4.93 lv1 a:0x43F740-0x43F750].
        (
            [with_word(0x0002_0002, 1), av_param_command(0, &[(0, 0x18)])].concat(),
            PARAM_AFTER_WAITING_REFUSAL,
        ),
    ] {
        assert_eq!(first_write(&command), refused(refusal), "{command:02x?}");
    }
    assert_replies(&unhandled[..RX_BUFFER - 8], Vec::new());
    // The most bytes of one read [OFW-4.93 lv1 a:0x439C2C-0x439C30], as one
    // command with no handler.
    let mut longest = vec![0; 2047];
    longest[..8].copy_from_slice(&[2, 5, 0x07, 0xFB, 0, 3, 0, 2]);
    assert_replies(&longest, Vec::new());
}

#[test]
fn the_replies_follow_the_held_bytes_and_a_reply_past_the_free_bytes_is_a_refusal() {
    let send = first_send();
    let room = RX_BUFFER - first_replies().len();
    let storage = storage(&send);
    let held = vec![0xEE; room];
    assert_eq!(
        write_in(&holding(&held), &storage, send.len()),
        HypercallDisposition::Answered(queued(send.len(), &held, first_replies()))
    );
    assert_eq!(
        write_in(&holding(&vec![0xEE; room + 1]), &storage, send.len()),
        refused(RECEIVE_BUFFER_REFUSAL)
    );
}

#[test]
fn a_reply_under_the_kernel_s_receive_mask_raises_the_bit_of_port_0() {
    // The kernel sets each trigger to the buffer size less 1, and the mask 2
    // after an empty read [OFW-4.93 lv2_kernel a:0x80000000000177bc-0x80000000000177ec]
    // [OFW-4.93 lv2_kernel a:0x8000000000016b9c-0x8000000000016bc4]. The bit of
    // port 0 has the value 1 << 63 [OFW-4.93 lv1 a:0x2F2214-0x2F2248].
    let mut uart = UartState::default();
    uart.apply(UartChange::PortParamsSet(VirtualUartPortParams {
        port: PORT,
        tx_trigger: RX_BUFFER as u64 - 1,
        rx_trigger: RX_BUFFER as u64 - 1,
        interrupt_mask: 2,
    }));
    let send = first_send();
    let mut raised = received(send.len(), first_replies());
    raised.push_change(UartChange::ShadowSet(VirtualUartShadowWrite {
        index: 0,
        value: 1 << 63,
    }));
    raised.push_change(UartChange::AvRepliesWritten(first_replies()));
    assert_eq!(
        write_in(&uart, &storage(&send), send.len()),
        HypercallDisposition::Answered(raised)
    );

    // The free bytes that the status compares with the trigger also count the
    // bytes that the buffer held before [OFW-4.93 lv1 a:0x2F2208-0x2F2210].
    let held = [0xEE; 3];
    let mut uart = holding(&held);
    uart.apply(UartChange::PortParamsSet(VirtualUartPortParams {
        port: PORT,
        tx_trigger: RX_BUFFER as u64 - 1,
        rx_trigger: (RX_BUFFER - held.len() - first_replies().len()) as u64,
        interrupt_mask: 2,
    }));
    let mut raised = received(send.len(), [&held[..], &first_replies()].concat());
    raised.push_change(UartChange::ShadowSet(VirtualUartShadowWrite {
        index: 0,
        value: 1 << 63,
    }));
    raised.push_change(UartChange::AvRepliesWritten(first_replies()));
    assert_eq!(
        write_in(&uart, &storage(&send), send.len()),
        HypercallDisposition::Answered(raised)
    );
}

#[test]
fn a_write_stores_the_mute_control_only_when_lv1_s_audio_commands_change_it() {
    let init = short(0x0200_0001);
    let video_init = short(0x0100_0001);
    // [OFW-4.93 vsh/module/vsh.self a:0x5E51C0-0x5E51D8]
    let mute = |port: u32, value: u32| with_words(0x0200_0003, &[port << 24, value << 24]);
    let active = with_word(0x0200_0004, 0x0030_0403);
    let inactive = with_word(0x0200_0005, 0x0030_0403);
    let short_mute = with_word(0x0200_0003, 0x2000_0000);
    for (stored, send, ids, after) in [
        // [OFW-4.93 lv1 a:0x436F0C-0x436F20]
        (0x3F, init.clone(), &[0x0200_0001][..], 0x3F),
        (0x0E, init.clone(), &[0x0200_0001], 0x3F),
        (0x3E, video_init.clone(), &[0x0100_0001], 0x3E),
        // The AV port selects the bits
        // [OFW-4.93 lv1 a:0x436CB8-0x436D30] [OFW-4.93 lv1 a:0x43629C-0x4362AC]
        // [OFW-4.93 lv1 a:0x436488-0x4364B4].
        (0, mute(0x20, 0xFF), &[0x0200_0003], 0x20),
        (0x3F, mute(0x20, 0), &[0x0200_0003], 0x1F),
        (0, mute(0x21, 1), &[0x0200_0003], 0x10),
        (0x3F, mute(0x21, 0), &[0x0200_0003], 0x2F),
        (0, mute(0, 1), &[0x0200_0003], 0x0F),
        (0x3F, mute(1, 0), &[0x0200_0003], 0x30),
        (0x3F, mute(0x10, 0), &[0x0200_0003], 0x30),
        (0, mute(0x11, 0x80), &[0x0200_0003], 0x0F),
        (0x3F, mute(2, 0), &[0x0200_0003], 0x3F),
        // lv1 takes the value from +12, which is the next command here
        // [OFW-4.93 lv1 a:0x436D28].
        (
            0,
            [short_mute, video_init.clone()].concat(),
            &[0x0200_0003, 0x0100_0001],
            0x20,
        ),
        // [OFW-4.93 lv1 a:0x4373E0-0x4373F4]
        (0xE03F, active.clone(), &[0x0200_0004], 0xE020),
        (
            0x3F,
            with_word(0x0200_0004, 0x8000_0000),
            &[0x0200_0004],
            0x20,
        ),
        // [OFW-4.93 lv1 a:0x437740-0x437760] [OFW-4.93 lv1 a:0x4374D8-0x437510]
        (0x2000, inactive.clone(), &[0x0200_0005], 0x201F),
        (0, with_word(0x0200_0005, 1 << 31), &[0x0200_0005], 0x1F),
        (
            0,
            [inactive, active].concat(),
            &[0x0200_0005, 0x0200_0004],
            0,
        ),
    ] {
        let replies: Vec<u8> = ids.iter().flat_map(|&id| reply(id, 0, &[])).collect();
        let mut expected = queued(send.len(), &[], replies);
        if after != stored {
            expected.effects.push(Effect::SharedWriteIntent {
                range: mute_word(),
                bytes: WritePayload::new(u32::to_be_bytes(after).to_vec()),
                source: UnitId::new(1),
                source_time: GuestTicks::new(27_683),
            });
        }
        assert_eq!(
            write_in(
                &UartState::default(),
                &gpu_storage(&send, stored),
                send.len()
            ),
            HypercallDisposition::Answered(expected),
            "{stored:#x} {send:02x?}"
        );
    }
    // A command with a wrong length changes no register
    // [OFW-4.93 lv1 a:0x439954-0x43996C].
    let long_init = with_word(0x0200_0001, 0);
    assert_eq!(
        write_in(
            &UartState::default(),
            &gpu_storage(&long_init, 0x3E),
            long_init.len()
        ),
        HypercallDisposition::Answered(queued(long_init.len(), &[], reply(1, 10, &[])))
    );
}

/// The mute control of the audio device.
fn mute_word() -> ByteRange {
    ByteRange::new(GuestAddr::new(AUDIO_REGISTER_BASE + AX_MCTRL), 4).expect("a word")
}

/// [`storage`] with the GPU's memory, after a store of `stored` to the mute
/// control of the audio device.
fn gpu_storage(send: &[u8], stored: u32) -> GuestMemory {
    let mut mem = storage(send);
    install_gpu_memory(&mut mem, "4.93").expect("the GPU's memory");
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(mute_word(), &u32::to_be_bytes(stored)));
    staging.drain_into(&mut mem).expect("an accepted store");
    mem
}
