use super::*;
use crate::answer::UnmodelledError;
use crate::answer::{HypercallAnswer, HypercallDisposition};
use crate::group::interrupt::raise::RaiseState;
use crate::group::interrupt::InterruptGroupState;
use crate::group::uart::shadow::{StatusInput, VirtualUartShadowWrite};
use crate::group::uart::{UartChange, UartState};
use crate::request::HypercallRequest;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::SET_VIRTUAL_UART_PARAM;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's call that adds bits to a port's mask
/// [OFW-4.93 lv2_kernel a:0x8000000000016ac8].
const KERNEL_ADD_MASK_SC: u64 = 0x8000_0000_0001_6ac8;

/// The service ports and their receive buffer sizes in the capture
/// `lv2_vuart_port_params`.
const SERVICE_PORTS: [(u64, u64); 3] = [(0, 0x800), (2, 0x800), (10, 0x1000)];

const TX_RAISE: &str = "the transmit bit 1 of a virtual UART interrupt mask on a port whose peer \
                        holds no more bytes than the transmit trigger, with which lv1 raises the \
                        port's interrupt";

const TX_UNKNOWN: &str = "the transmit bit 1 of a virtual UART interrupt mask on a port whose \
                          peer and traffic no source gives";

const RX_UNKNOWN: &str = "the receive bit 2 of a virtual UART interrupt mask on a port whose \
                          peer and traffic no source gives";

const DISCONNECT_UNKNOWN: &str = "the disconnect bit 4 of a virtual UART interrupt mask on a port \
                                  whose peer and traffic no source gives";

fn params(port: u64, tx: u64, rx: u64, mask: u64) -> VirtualUartPortParams {
    VirtualUartPortParams {
        port,
        tx_trigger: tx,
        rx_trigger: rx,
        interrupt_mask: mask,
    }
}

/// A thread 0 call of hypercall 164 at the kernel's `sc` that adds bits
/// to the mask.
fn request(port: u64, param: u64, value: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..3].copy_from_slice(&[port, param, value]);
    HypercallRequest {
        unit: UnitId::new(1),
        number: SET_VIRTUAL_UART_PARAM,
        inputs,
        pc: KERNEL_ADD_MASK_SC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(26_552),
        time_base: 0,
    }
}

/// lv1 returns 0 [OFW-4.93 lv1 a:0x2F3DC8-0x2F3DCC], and the vector's
/// entry zeroes r4 to r10 [OFW-4.93 lv1 a:0x0C08].
fn set(params: VirtualUartPortParams) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, [0; 7]);
    answer.push_change(UartChange::PortParamsSet(params));
    HypercallDisposition::Answered(answer)
}

/// `set_param` on `uart`, with no interrupt state and no storage.
fn set_param(
    r: &HypercallRequest,
    firmware: Option<&str>,
    uart: &UartState,
) -> HypercallDisposition {
    let interrupt = InterruptGroupState::default();
    let storage = GuestMemory::new(0);
    let input = StatusInput {
        uart,
        raise: RaiseState {
            bitmaps: interrupt.bitmaps(),
            ports: interrupt.ports(),
            paused: interrupt.paused(),
            storage: &storage,
        },
    };
    crate::group::uart::set_param::set_param(r, firmware, &input)
}

#[test]
fn the_kernel_s_mask_2_on_each_service_port_after_its_open_raises_nothing_and_is_kept() {
    // The kernel's open sets each trigger to the buffer size less 1, then
    // the mask 0 [OFW-4.93 lv2_kernel a:0x80000000000177bc-0x80000000000177ec].
    // After an empty read it adds 2 to the mask
    // [OFW-4.93 lv2_kernel a:0x8000000000016bbc-0x8000000000016bc4]
    // [OFW-4.93 lv2_kernel a:0x8000000000016aa8-0x8000000000016ac8].
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let storage = GuestMemory::new(0x1000);
    for (port, size) in SERVICE_PORTS {
        for (param, value) in [(0, size - 1), (1, size - 1), (2, 0), (2, 2)] {
            let answer = hv.dispatch_with(&request(port, param, value), &storage);
            assert!(
                matches!(answer, HypercallDisposition::Answered(ref a) if a.r3 == 0),
                "port {port} param {param}: {answer:?}"
            );
        }
        assert_eq!(
            hv.groups().uart().port_params(port),
            params(port, size - 1, size - 1, 2),
            "port {port}"
        );
    }
}

#[test]
fn mask_2_on_an_empty_service_port_raises_the_shadow_bit_only_once_the_receive_trigger_reaches_the_size(
) {
    for (port, size) in SERVICE_PORTS {
        for rx in [0, 1, size - 1] {
            assert_eq!(
                shadow_step("4.93", &params(port, 0, rx, 2), 0, false),
                Ok(ShadowStep::Keep),
                "port {port} rx {rx:#x}"
            );
        }
        for rx in [size, size + 1, u64::MAX] {
            assert_eq!(
                shadow_step("4.93", &params(port, 0, rx, 2), 0, false),
                Ok(ShadowStep::Raise),
                "port {port} rx {rx:#x}"
            );
        }
    }
}

#[test]
fn the_transmit_bit_on_a_service_port_gets_the_transmit_refusal_for_each_transmit_trigger() {
    // The traffic gives the peer's receive buffer no byte, which is not above
    // any transmit trigger.
    for (port, size) in SERVICE_PORTS {
        for mask in [1, 3, 5, 7] {
            for tx in [0, size - 1, u64::MAX] {
                assert_eq!(
                    shadow_step("4.93", &params(port, tx, size - 1, mask), 0, false),
                    Err(UnmodelledError::new(TX_RAISE)),
                    "port {port} mask {mask} tx {tx:#x}"
                );
            }
        }
    }
}

#[test]
fn the_disconnect_bit_on_a_service_port_raises_nothing() {
    // A service port's peer has a reference, so the status has no
    // disconnect bit.
    for (port, size) in SERVICE_PORTS {
        for mask in [4, 6] {
            assert_eq!(
                shadow_step("4.93", &params(port, 0, size - 1, mask), 0, false),
                Ok(ShadowStep::Keep),
                "port {port} mask {mask}"
            );
        }
    }
}

#[test]
fn a_mask_of_0_raises_nothing_on_any_port_for_any_trigger() {
    for port in [0, 2, 10] {
        for trigger in [0, u64::MAX] {
            assert_eq!(
                shadow_step("4.93", &params(port, trigger, trigger, 0), 0, false),
                Ok(ShadowStep::Keep),
                "port {port} trigger {trigger:#x}"
            );
        }
    }
}

#[test]
fn a_mask_on_a_port_whose_traffic_is_not_held_is_a_refusal_that_names_its_lowest_bit() {
    // 4.92 has no port row, so CellGov holds no traffic for port 10 and each
    // bit of the mask can raise its interrupt.
    for (mask, what) in [
        (1, TX_UNKNOWN),
        (2, RX_UNKNOWN),
        (3, TX_UNKNOWN),
        (4, DISCONNECT_UNKNOWN),
        (5, TX_UNKNOWN),
        (6, RX_UNKNOWN),
        (7, TX_UNKNOWN),
    ] {
        assert_eq!(
            shadow_step("4.92", &params(10, 0, 0xfff, mask), 0, false),
            Err(UnmodelledError::new(what)),
            "mask {mask}"
        );
    }
}

#[test]
fn a_trigger_call_on_a_service_port_with_mask_2_raises_only_at_the_receive_buffer_size() {
    // lv1 computes the status after a trigger call too
    // [OFW-4.93 lv1 a:0x2F3D70-0x2F3DC4].
    let mut uart = UartState::default();
    uart.apply(UartChange::PortParamsSet(params(10, 0xfff, 0xfff, 2)));
    let r = request(10, 1, 0x1000);
    let HypercallDisposition::Answered(mut raised) = set(params(10, 0xfff, 0x1000, 2)) else {
        panic!("an answer");
    };
    raised.push_change(UartChange::ShadowSet(VirtualUartShadowWrite {
        index: 0,
        value: 1 << 53,
    }));
    assert_eq!(
        set_param(&r, Some("4.93"), &uart),
        HypercallDisposition::Answered(raised)
    );
    assert_eq!(
        set_param(&request(10, 1, 0xffe), Some("4.93"), &uart),
        set(params(10, 0xfff, 0xffe, 2))
    );
    // A transmit trigger call computes the status too, with the kept receive
    // trigger.
    uart.apply(UartChange::PortParamsSet(params(0, 0x7ff, 0x800, 2)));
    let HypercallDisposition::Answered(mut raised) = set(params(0, 0x10, 0x800, 2)) else {
        panic!("an answer");
    };
    raised.push_change(UartChange::ShadowSet(VirtualUartShadowWrite {
        index: 0,
        value: 1 << 63,
    }));
    assert_eq!(
        set_param(&request(0, 0, 0x10), Some("4.93"), &uart),
        HypercallDisposition::Answered(raised)
    );
}
