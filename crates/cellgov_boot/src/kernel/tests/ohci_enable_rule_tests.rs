//! The kernel's store to HcInterruptEnable on a companion controller, and
//! the line that the enables give after it.

use cellgov_mem::{DmaWindow, DmaWindowChange, Line, RegisterWord};
use cellgov_ps3_abi::hw::ohci::{
    HCFS_USB_OPERATIONAL, HC_COMMAND_STATUS, HC_COMMAND_STATUS_HCR, HC_CONTROL, HC_CONTROL_HCFS,
    HC_INTERRUPT_DISABLE, HC_INTERRUPT_ENABLE, HC_INTERRUPT_MIE, HC_INTERRUPT_SOURCES,
    OHCI_ENABLE_STORES,
};

use super::ohci_declare_tests::{bases, declared, step, RESET_STORE, STATE_STORE};

/// The kernel's enable store [OFW-4.93 lv2_kernel a:0x800000000024ECC8].
const ENABLE_STORE: u64 = 0x8000_0000_0024_ECC8;

/// The word of the enable store: MIE, RHSC, UE, WDH and SO
/// [OFW-4.93 lv2_kernel a:0x800000000024ECAC-0x800000000024ECB8].
const SETUP_ENABLE: u32 = 0x8000_0053;

/// The load of HcControl after the enable store.
const OPERATIONAL_LOAD: u64 = 0x8000_0000_0024_ECCC;

/// The store of HcControl that writes the loaded word back.
const OPERATIONAL_STORE: u64 = 0x8000_0000_0024_ECD4;

fn line(mem: &cellgov_mem::GuestMemory, base: u64) -> Option<Line> {
    mem.register_lines()
        .into_iter()
        .find(|&(file, _)| file == base + HC_CONTROL)
        .map(|(_, line)| line)
}

#[test]
fn the_kernel_s_setup_enable_store_is_its_table_s_only_row_and_a_declared_writer() {
    assert_eq!(OHCI_ENABLE_STORES.len(), 1);
    assert_eq!(OHCI_ENABLE_STORES[0].store, ENABLE_STORE);
    assert_eq!(OHCI_ENABLE_STORES[0].register, HC_INTERRUPT_ENABLE);
    let base = bases()[0];
    let mem = declared();
    let enable = base + HC_INTERRUPT_ENABLE;
    assert!(!mem.register_store_accepted(enable, SETUP_ENABLE, ENABLE_STORE + 4));
    assert!(mem.register_store_accepted(enable, SETUP_ENABLE, ENABLE_STORE));
}

/// The software reset makes each enable and each status bit but
/// UnrecoverableError a known 0, and UnrecoverableError is a known 0 by
/// the machine's configuration. The kernel's halt then stores USBRESET to
/// HcControl. So each enabled source has a known 0 status bit, and the
/// line stays low.
///
/// [OHCI p:43 s:5.1.2.1] In USBRESET, only an OwnershipChange interrupt can occur.
#[test]
fn after_the_software_reset_the_enable_store_sets_its_bits_and_leaves_the_line_low() {
    let bases = bases();
    assert_eq!(bases.len(), 2);
    for base in bases {
        let mut mem = declared();
        let reset = HC_COMMAND_STATUS_HCR;
        assert!(step(&mut mem, base + HC_COMMAND_STATUS, reset, RESET_STORE));
        assert!(
            step(&mut mem, base + HC_CONTROL, 0, STATE_STORE),
            "{base:x}"
        );
        let enable = base + HC_INTERRUPT_ENABLE;
        assert!(
            step(&mut mem, enable, SETUP_ENABLE, ENABLE_STORE),
            "{base:x}"
        );
        let defined = HC_INTERRUPT_SOURCES | HC_INTERRUPT_MIE;
        let word = mem.register_word(enable).unwrap();
        assert_eq!(
            RegisterWord {
                value: word.value,
                known: word.known & defined,
            },
            RegisterWord {
                value: SETUP_ENABLE,
                known: defined,
            },
            "{base:x}"
        );
        // [OHCI p:116 s:7.1.6] A read of HcInterruptDisable returns HcInterruptEnable.
        let disable = mem.register_word(base + HC_INTERRUPT_DISABLE);
        assert_eq!(disable, Some(word), "{base:x}");
        assert_eq!(line(&mem, base), Some(Line::Low), "{base:x}");
    }
}

/// With no software reset, no source gives the status bits of the enabled
/// sources, so the line is unknown.
#[test]
fn without_the_software_reset_the_enable_store_leaves_the_line_unknown() {
    let base = bases()[0];
    let mut mem = declared();
    let enable = base + HC_INTERRUPT_ENABLE;
    assert!(step(&mut mem, enable, SETUP_ENABLE, ENABLE_STORE));
    assert_eq!(line(&mem, base), Some(Line::Unknown));
}

/// [OHCI p:115 s:7.1.5] Writing a 1 to a bit of HcInterruptEnable sets it, and writing a 0 leaves it unchanged.
#[test]
fn the_enable_store_makes_no_reserved_bit_known_and_a_written_zero_keeps_the_bit() {
    let base = bases()[0];
    let mut mem = declared();
    let enable = base + HC_INTERRUPT_ENABLE;
    let reserved = 0x0000_0100;
    assert_eq!((HC_INTERRUPT_SOURCES | HC_INTERRUPT_MIE) & reserved, 0);
    assert!(step(
        &mut mem,
        enable,
        SETUP_ENABLE | reserved,
        ENABLE_STORE
    ));
    let first = mem.register_word(enable).unwrap();
    assert_eq!(first.known, SETUP_ENABLE);
    assert_eq!(first.value & first.known, SETUP_ENABLE);
    assert!(step(&mut mem, enable, HC_INTERRUPT_MIE, ENABLE_STORE));
    assert_eq!(mem.register_word(enable), Some(first));
    assert!(step(&mut mem, enable, 0, ENABLE_STORE));
    assert_eq!(mem.register_word(enable), Some(first));
}

/// [OHCI p:115 s:7.1.5] A hardware interrupt is requested when a status bit, its enable bit and MIE are set.
#[test]
fn an_hccontrol_store_is_refused_once_the_enable_store_has_set_its_bits() {
    let base = bases()[0];
    let mut mem = declared();
    let control = base + HC_CONTROL;
    let reset = HC_COMMAND_STATUS_HCR;
    assert!(step(&mut mem, base + HC_COMMAND_STATUS, reset, RESET_STORE));
    assert!(step(&mut mem, control, 0, STATE_STORE));
    assert!(mem.register_store_accepted(control, 0, STATE_STORE));
    let enable = base + HC_INTERRUPT_ENABLE;
    assert!(step(&mut mem, enable, SETUP_ENABLE, ENABLE_STORE));
    assert!(!mem.register_store_accepted(control, 0, STATE_STORE));
}

/// The load at [OFW-4.93 lv2_kernel a:0x800000000024ECCC] keeps no bit,
/// and its store back enters USBOPERATIONAL with the lists enabled
/// [OFW-4.93 lv2_kernel a:0x800000000024ECD0-0x800000000024ECD4]. The run
/// takes the load. No HcHCCA store names a schedule to walk, so the run
/// refuses the store.
#[test]
fn the_operational_load_is_taken_and_its_store_is_refused_with_no_hcca() {
    let base = bases()[0];
    let mut mem = declared();
    let window = DmaWindow {
        bus: 1,
        device: 1,
        bus_address: 0xC000_0000,
        real: 0,
        length: 0x1000,
    };
    mem.apply_dma_window_change(DmaWindowChange::Map(window))
        .unwrap();
    let reset = HC_COMMAND_STATUS_HCR;
    assert!(step(&mut mem, base + HC_COMMAND_STATUS, reset, RESET_STORE));
    let control = base + HC_CONTROL;
    assert!(step(&mut mem, control, 0, STATE_STORE));
    let enable = base + HC_INTERRUPT_ENABLE;
    assert!(step(&mut mem, enable, SETUP_ENABLE, ENABLE_STORE));
    assert_eq!(
        mem.register_read(control, OPERATIONAL_LOAD).map(|r| r.0),
        Some(control)
    );
    let word = mem.register_word(control).unwrap();
    let operational = word.value | 0xBF;
    assert_eq!(operational & HC_CONTROL_HCFS, HCFS_USB_OPERATIONAL);
    assert!(!mem.register_store_accepted(control, operational, OPERATIONAL_STORE));
}
