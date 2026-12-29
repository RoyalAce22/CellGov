use super::*;
use crate::group::interrupt::InterruptGroupState;
use crate::group::memory::region::MemoryState;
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

/// The 44-byte command `SET_ACP_PACKET` with the packet type `kind` for the
/// AV port `port` [OFW-4.93 vsh/module/vsh.self a:0x5E0658-0x5E0694].
fn acp_packet(port: u8, kind: u8) -> Vec<u8> {
    let mut command = [&[2, 5, 0, 40][..], &0x0002_0004u32.to_be_bytes()].concat();
    command.extend([port, kind, 0, 0]);
    command.resize(44, 0xA5);
    command
}

/// A reply with the low halfword `length` of its header, the marked id, the
/// status and the body [OFW-4.93 lv1 a:0x43A98C-0x43A9BC].
fn reply(id: u32, status: u8, body: &[u8]) -> Vec<u8> {
    let length = 8 + body.len() as u8;
    let marked = (id | 1 << 31).to_be_bytes();
    [&[2, 5, 0, length][..], &marked, &[0, 0, 0, status], body].concat()
}

/// The three commands that the 4.93 shell sends first, in one write.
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

fn queued(written: usize, bytes: Vec<u8>) -> HypercallAnswer {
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
        HypercallDisposition::Answered(queued(command.len(), replies)),
        "{command:02x?}"
    );
}

fn refused(what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: WRITE_VIRTUAL_UART,
        unit: UnitId::new(1),
        pc: KERNEL_SC,
        what,
    })
}

#[test]
fn each_write_queues_the_replies_that_lv1_gives_for_its_commands_in_order() {
    let version_3 = [&[2, 4, 0, 4][..], &0x0001_0002u32.to_be_bytes()].concat();
    let length_fffc = |minor: u8| vec![2, minor, 0xFF, 0xFC, 0, 0, 0, 3];
    let long_audio_init = with_word(0x0200_0001, 0);
    let unhandled = short(0x0003_0002);
    let cases = [
        (first_send(), first_replies()),
        // The body depends on bit 31 of the event word
        // [OFW-4.93 lv1 a:0x445DB4-0x445DE0].
        (with_word(1, 3), reply(1, 0, &[])),
        // One HDMI output, one AV multi output, one S/PDIF output, no CEC.
        (short(3), reply(3, 0, &[0, 1, 0, 1, 0, 1, 0, 0])),
        (with_word(6, 0x3F), reply(6, 0, &[])),
        (short(0x000A_0002), reply(0x000A_0002, 0, &[0; 4])),
        (short(0x0100_0006), reply(0x0100_0006, 0, &[0; 4])),
        (acp_packet(0, 5), reply(0x0002_0004, 0, &[])),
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
            [reply(3, 0, &[0, 1, 0, 1, 0, 1, 0, 0]), reply(2, 3, &[])].concat(),
        ),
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
    assert_eq!(unanswered(0x0003_0002), None);
    for port in GAME_OS_SERVICE_PORTS {
        if port.service != VirtualUartService::AvManager {
            continue;
        }
        let firmware = port.firmware;
        for &id in AV_HANDLED_COMMANDS {
            assert!(
                game_os_av_command(firmware, id).is_some() || unanswered(id).is_some(),
                "a write at {firmware} drops command {id:#010x} with no reply and no refusal"
            );
        }
    }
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
    for port in [1, 2, 0x10, 0xFF] {
        assert_eq!(
            first_write(&acp_packet(port, 1)),
            refused(ACP_PORT_REFUSAL),
            "port {port:#x}"
        );
    }
    assert_replies(&unhandled[..RX_BUFFER - 8], Vec::new());
}

#[test]
fn the_replies_follow_the_held_bytes_and_a_reply_past_the_free_bytes_is_a_refusal() {
    let send = first_send();
    let room = RX_BUFFER - first_replies().len();
    let storage = storage(&send);
    let held = vec![0xEE; room];
    assert_eq!(
        write_in(&holding(&held), &storage, send.len()),
        HypercallDisposition::Answered(queued(send.len(), [held, first_replies()].concat()))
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
    // [OFW-4.93 lv2_kernel a:0x8000000000016b9c-0x8000000000016bc4]. The bit is
    // 63 - 0 [OFW-4.93 lv1 a:0x2F2214-0x2F2248].
    let mut uart = UartState::default();
    uart.apply(UartChange::PortParamsSet(VirtualUartPortParams {
        port: PORT,
        tx_trigger: RX_BUFFER as u64 - 1,
        rx_trigger: RX_BUFFER as u64 - 1,
        interrupt_mask: 2,
    }));
    let send = first_send();
    let mut raised = queued(send.len(), first_replies());
    raised.push_change(UartChange::ShadowSet(VirtualUartShadowWrite {
        index: 0,
        value: 1 << 63,
    }));
    assert_eq!(
        write_in(&uart, &storage(&send), send.len()),
        HypercallDisposition::Answered(raised)
    );
}

#[test]
fn only_an_audio_init_that_lv1_runs_after_a_store_that_changed_the_mute_control_is_a_refusal() {
    // lv1 stores 0x3003F in the mute control for the command
    // [OFW-4.93 lv1 a:0x436F0C-0x436F20].
    let word = ByteRange::new(GuestAddr::new(AUDIO_REGISTER_BASE + AX_MCTRL), 4).expect("a word");
    let answered =
        |send: &[u8], replies: Vec<u8>| HypercallDisposition::Answered(queued(send.len(), replies));
    let long_audio_init = with_word(0x0200_0001, 0);
    let video_init = short(0x0100_0001);
    for (stored, send, expected) in [
        (0x3F, first_send(), answered(&first_send(), first_replies())),
        (0x3E, first_send(), refused(AUDIO_INIT_REFUSAL)),
        (
            0x3E,
            video_init.clone(),
            answered(&video_init, reply(0x0100_0001, 0, &[])),
        ),
        (
            0x3E,
            long_audio_init.clone(),
            answered(&long_audio_init, reply(1, 10, &[])),
        ),
    ] {
        let mut mem = storage(&send);
        install_gpu_memory(&mut mem, "4.93").expect("the GPU's memory");
        let mut staging = StagingMemory::new();
        staging.stage(StagedWrite::new(word, &u32::to_be_bytes(stored)));
        staging.drain_into(&mut mem).expect("an accepted store");
        assert_eq!(
            write_in(&UartState::default(), &mem, send.len()),
            expected,
            "{stored:#x} {send:02x?}"
        );
    }
}
