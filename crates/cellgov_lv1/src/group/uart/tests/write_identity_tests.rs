use super::*;
use crate::group::uart::VirtualUartPortParams;
use crate::identity::SYNTHETIC_CONSOLE_IDENTITY;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_mem::{PageSize, Region};
use cellgov_ps3_abi::lv1::uart::{DISPATCHER_HEADER_BYTES, DISPATCHER_REPLY_DATA_OFFSET};
use cellgov_time::GuestTicks;

/// The dispatcher manager's port [OFW-4.93 lv1 a:0x5B7E7C-0x5B7E80].
const PORT: u64 = 10;

/// The counts of the kernel's class for request 0x19004 at 4.93
/// [OFW-4.93 lv2_kernel a:0x8000000000229f34].
const IDENTITY_BYTES: usize = 0x30;

/// The real address of the request bytes.
const REQUEST_ADDRESS: u64 = 0x0049_7940;

/// The header of a request 0x19004 of service 0x19000, with 0x30 request
/// and reply bytes.
fn header() -> [u8; 16] {
    let mut header = [0u8; 16];
    header[4..8].copy_from_slice(&0x19000u32.to_be_bytes());
    header[8..12].copy_from_slice(&(IDENTITY_BYTES as u32).to_be_bytes());
    header[12..].copy_from_slice(&(IDENTITY_BYTES as u32).to_be_bytes());
    header
}

/// The request bytes: the request id and the service id, then 0.
fn body() -> Vec<u8> {
    let mut body = vec![0u8; IDENTITY_BYTES];
    body[..8].copy_from_slice(&0x19004u64.to_be_bytes());
    body[8..16].copy_from_slice(&0x19000u64.to_be_bytes());
    body
}

/// The bytes that the port's receive buffer holds after the write that
/// completes the request, from a hypervisor that serves `identity`.
///
/// The write goes through [`Hypervisor::dispatch_with`], so the identity
/// that the hypervisor holds reaches the write handler.
fn received_after_write(identity: &ConsoleIdentity) -> Vec<u8> {
    let rx_buffer_size = game_os_virtual_uart_port("4.93", PORT)
        .expect("a row for the port")
        .rx_buffer_size;
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.set_console_identity(*identity);
    hv.apply_change_unchecked(
        UartChange::RequestBytesSent(PendingRequest::empty(PORT).with(&header())).into(),
    );
    hv.apply_change_unchecked(
        UartChange::PortParamsSet(VirtualUartPortParams {
            port: PORT,
            tx_trigger: rx_buffer_size - 1,
            rx_trigger: rx_buffer_size - 1,
            interrupt_mask: 0,
        })
        .into(),
    );
    let mut storage = GuestMemory::from_regions(vec![Region::new(
        0,
        0x80_0000,
        "real mode",
        PageSize::Page64K,
    )])
    .expect("one region");
    let range =
        ByteRange::new(GuestAddr::new(REQUEST_ADDRESS), IDENTITY_BYTES as u64).expect("a range");
    storage.apply_commit(range, &body()).expect("held");
    let mut inputs = [0; 8];
    inputs[..3].copy_from_slice(&[PORT, REQUEST_ADDRESS, IDENTITY_BYTES as u64]);
    let request = HypercallRequest {
        unit: UnitId::new(1),
        number: WRITE_VIRTUAL_UART,
        inputs,
        pc: 0,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(0),
        time_base: 0,
    };
    let disposition = hv.dispatch_with(&request, &storage);
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("the completing write is refused: {disposition:?}");
    };
    answer
        .changes
        .iter()
        .find_map(|change| match change {
            crate::StateChange::Uart(uart) => match uart.as_ref() {
                UartChange::ReceiveBufferSet(received) => Some(received.bytes.clone()),
                _ => None,
            },
            _ => None,
        })
        .expect("the answer fills the receive buffer")
}

#[test]
fn the_completing_write_queues_the_data_bytes_of_the_identity_the_hypervisor_holds() {
    let other = ConsoleIdentity {
        product_code: 0x85,
        product_sub_code: 3,
        ..SYNTHETIC_CONSOLE_IDENTITY
    };
    let data = DISPATCHER_HEADER_BYTES as usize + DISPATCHER_REPLY_DATA_OFFSET;
    for identity in [SYNTHETIC_CONSOLE_IDENTITY, other] {
        let received = received_after_write(&identity);
        assert_eq!(
            received[data..data + 8],
            identity.dispatcher_data(),
            "{identity:?}"
        );
    }
}
