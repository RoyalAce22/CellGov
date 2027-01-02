//! A write into a walked DMA window after the controller start and the
//! interrupt enable: a write to bytes that the walk did not read lands,
//! and a write to a walked byte is refused.

use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, MemError, StagedWrite, StagingMemory};
use cellgov_ps3_abi::hw::ehci::{USBCMD, USBINTR};

use super::ehci_setup_tests::store;
use super::ehci_start_tests::{before_start, registers, KERNEL_START, READ_BACK, WINDOW};

/// [EHCI p:23 s:2.3.3] Bit 0 of USBINTR is USB Interrupt Enable, a source that the walk supports.
const USB_INTERRUPT_ENABLE: u32 = 0x01;

/// The overlay token of the first queue head, which the start walks.
const WALKED_TOKEN: u64 = 0x18;

/// The bytes that the start does not walk: word 8 of the first queue
/// head, memory after the ring of queue heads in the same window, and
/// word 7 of the first queue head, which follows the walked overlay token.
const UNWALKED: [u64; 3] = [0x20, 0x200, 0x1C];

/// The bytes that the unwalked writes put over zero memory.
const WRITTEN: [u8; 8] = [0xAA; 8];

fn range(real: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(WINDOW.real + real), 8).unwrap()
}

/// A declared memory after the kernel's start, with USB Interrupt
/// enabled in USBINTR.
fn enabled() -> GuestMemory {
    let mut mem = before_start(true);
    let [cmd, _] = registers();
    store(&mut mem, cmd, KERNEL_START).unwrap();
    store(&mut mem, cmd - USBCMD + USBINTR, USB_INTERRUPT_ENABLE).unwrap();
    mem
}

fn drain(mem: &mut GuestMemory, real: u64) -> Result<usize, MemError> {
    let mut staged = StagingMemory::new();
    staged.stage(StagedWrite::new(range(real), &WRITTEN));
    let drained = staged.drain_into(mem);
    staged.clear();
    drained
}

#[test]
fn a_write_to_bytes_that_the_walk_did_not_read_lands_and_keeps_the_read_back() {
    assert_eq!(UNWALKED.len(), 3);
    for real in UNWALKED {
        let mut mem = enabled();
        let [cmd, _] = registers();
        let before = mem.register_read(cmd, READ_BACK).map(|(_, b)| b.to_vec());
        assert!(before.is_some(), "{real:#x}");
        assert_ne!(
            mem.read(range(real)).unwrap().to_vec(),
            WRITTEN,
            "{real:#x}"
        );
        mem.apply_commit(range(real), &WRITTEN).unwrap();
        assert_eq!(
            mem.read(range(real)).unwrap().to_vec(),
            WRITTEN,
            "{real:#x}"
        );
        let after = mem.register_read(cmd, READ_BACK).map(|(_, b)| b.to_vec());
        assert_eq!(after, before, "{real:#x}");
    }
}

#[test]
fn a_staged_write_to_bytes_that_the_walk_did_not_read_lands() {
    for real in UNWALKED {
        let mut mem = enabled();
        assert_eq!(drain(&mut mem, real), Ok(1), "{real:#x}");
        assert_eq!(
            mem.read(range(real)).unwrap().to_vec(),
            WRITTEN,
            "{real:#x}"
        );
    }
}

#[test]
fn a_write_to_a_walked_byte_is_refused_while_the_walked_source_is_enabled() {
    let mut mem = enabled();
    let refused = mem.apply_commit(range(WALKED_TOKEN), &[0; 8]);
    assert!(
        matches!(refused, Err(MemError::RegisterChangeUnsettled { addr, .. }) if addr == WINDOW.real + WALKED_TOKEN),
        "{refused:?}"
    );
    let refused = drain(&mut mem, WALKED_TOKEN);
    assert!(
        matches!(refused, Err(MemError::RegisterChangeUnsettled { addr, .. }) if addr == WINDOW.real + WALKED_TOKEN),
        "{refused:?}"
    );
}

#[test]
fn a_walked_byte_written_after_an_unwalked_write_of_its_batch_is_refused() {
    let mut mem = enabled();
    let [unwalked, ..] = UNWALKED;
    let before = mem.read(range(unwalked)).unwrap().to_vec();
    let mut staged = StagingMemory::new();
    staged.stage(StagedWrite::new(range(unwalked), &WRITTEN));
    staged.stage(StagedWrite::new(range(WALKED_TOKEN), &[0; 8]));
    let refused = staged.drain_into(&mut mem);
    staged.clear();
    assert!(
        matches!(refused, Err(MemError::RegisterChangeUnsettled { addr, .. }) if addr == WINDOW.real + WALKED_TOKEN),
        "{refused:?}"
    );
    assert_eq!(mem.read(range(unwalked)).unwrap().to_vec(), before);
}
