//! The kernel's stores to the Root Hub descriptor of each OpenHCI
//! companion controller at 4.93, and its read of NumberDownstreamPorts,
//! through the declared device MMIO.

use cellgov_mem::{GuestMemory, RegisterWord};
use cellgov_ps3_abi::hw::ohci::{
    HC_COMMAND_STATUS, HC_COMMAND_STATUS_HCR, HC_CONTROL, HC_RH_DESCRIPTOR_A, HC_RH_DESCRIPTOR_B,
};

use super::ohci_declare_tests::{bases, declared, step, RESET_STORE, STATE_STORE};
use super::ohci_pointer_tests::halted;

/// [OFW-4.93 lv2_kernel a:0x800000000024EC58] stw r0,72(r11).
const RH_A_STORE: u64 = 0x8000_0000_0024_EC58;
/// [OFW-4.93 lv2_kernel a:0x800000000024EC5C] stw r9,76(r11).
const RH_B_STORE: u64 = 0x8000_0000_0024_EC5C;
/// [OFW-4.93 lv2_kernel a:0x800000000024EC60] lwz r0,72(r11).
const RH_A_READ: u64 = 0x8000_0000_0024_EC60;

/// [OFW-4.93 lv2_kernel a:0x800000000024EC50] li r0,2304: PSM and OCPM.
const RH_A_VALUE: u32 = 0x900;
/// [OFW-4.93 lv2_kernel a:0x800000000024EC54] lis r9,0x6: PPCM of ports 1
/// and 2.
const RH_B_VALUE: u32 = 0x6_0000;

/// The NumberDownstreamPorts value of the controller of device 1, from the
/// console capture of the kernel's copies of it.
const DEVICE_1_PORTS: u32 = 2;

/// The memory after the halt of the controller at `base` and the kernel's
/// two Root Hub stores.
fn described(base: u64) -> GuestMemory {
    let mut mem = halted(base);
    assert!(step(
        &mut mem,
        base + HC_RH_DESCRIPTOR_A,
        RH_A_VALUE,
        RH_A_STORE
    ));
    assert!(step(
        &mut mem,
        base + HC_RH_DESCRIPTOR_B,
        RH_B_VALUE,
        RH_B_STORE
    ));
    mem
}

/// The Root Hub descriptor words of the controller at `base`.
fn descriptor(mem: &GuestMemory, base: u64) -> [Option<RegisterWord>; 2] {
    [HC_RH_DESCRIPTOR_A, HC_RH_DESCRIPTOR_B].map(|r| mem.register_word(base + r))
}

#[test]
fn only_the_device_1_descriptor_starts_with_its_port_count_known() {
    let mem = declared();
    let [first, second] = bases()[..] else {
        panic!("{:?}", bases());
    };
    // DeviceType (bit 10) is a known 0 at both controllers.
    let device_1 = RegisterWord {
        value: DEVICE_1_PORTS,
        known: 0x4FF,
    };
    let device_2 = RegisterWord {
        value: 0,
        known: 0x400,
    };
    let unknown = Some(RegisterWord::UNKNOWN);
    assert_eq!(descriptor(&mem, first), [Some(device_1), unknown]);
    assert_eq!(descriptor(&mem, second), [Some(device_2), unknown]);
}

#[test]
fn the_read_back_after_the_root_hub_stores_reads_2_ports_at_device_1_only() {
    let [first, second] = bases()[..] else {
        panic!("{:?}", bases());
    };
    let mem = described(first);
    let real = first + HC_RH_DESCRIPTOR_A;
    let word = 0x900 | DEVICE_1_PORTS;
    let read = mem.register_read(real, RH_A_READ);
    assert_eq!(read, Some((real, &word.to_be_bytes()[..])));
    let [a, b] = descriptor(&mem, first);
    // The writable fields, NDP and DT are known; bits 23:13 stay unknown.
    let expected_a = RegisterWord {
        value: word,
        known: 0xFF00_1FFF,
    };
    assert_eq!(a, Some(expected_a));
    // Bits 0 and 16 are reserved and stay unknown.
    let expected_b = RegisterWord {
        value: RH_B_VALUE,
        known: 0xFFFE_FFFE,
    };
    assert_eq!(b, Some(expected_b));
    let mem = described(second);
    assert_eq!(
        mem.register_read(second + HC_RH_DESCRIPTOR_A, RH_A_READ),
        None
    );
}

#[test]
fn a_root_hub_store_outside_a_known_usbreset_is_refused() {
    let base = bases()[0];
    let rh_a = base + HC_RH_DESCRIPTOR_A;
    let mem = declared();
    assert!(!mem.register_store_accepted(rh_a, RH_A_VALUE, RH_A_STORE));
    // The software reset moves the controller to USBSUSPEND.
    let mut mem = halted(base);
    assert!(mem.register_store_accepted(rh_a, RH_A_VALUE, RH_A_STORE));
    let reset = HC_COMMAND_STATUS_HCR;
    assert!(step(&mut mem, base + HC_COMMAND_STATUS, reset, RESET_STORE));
    assert!(!mem.register_store_accepted(rh_a, RH_A_VALUE, RH_A_STORE));
}

#[test]
fn a_root_hub_store_by_an_undeclared_instruction_is_refused() {
    let base = bases()[0];
    let mem = halted(base);
    let rh_b = base + HC_RH_DESCRIPTOR_B;
    assert!(mem.register_store_accepted(rh_b, RH_B_VALUE, RH_B_STORE));
    assert!(!mem.register_store_accepted(rh_b, RH_B_VALUE, RH_A_STORE));
    assert!(!mem.register_store_accepted(rh_b, RH_B_VALUE, RH_B_STORE + 4));
}

#[test]
fn a_store_of_usbreset_and_a_software_reset_each_forget_the_written_fields() {
    let base = bases()[0];
    let initial = descriptor(&declared(), base);
    let mut mem = described(base);
    assert_ne!(descriptor(&mem, base), initial);
    assert!(step(&mut mem, base + HC_CONTROL, 0, STATE_STORE));
    assert_eq!(descriptor(&mem, base), initial);
    let mut mem = described(base);
    let reset = HC_COMMAND_STATUS_HCR;
    assert!(step(&mut mem, base + HC_COMMAND_STATUS, reset, RESET_STORE));
    assert_eq!(descriptor(&mem, base), initial);
}
