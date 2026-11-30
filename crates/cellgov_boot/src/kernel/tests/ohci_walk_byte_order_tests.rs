//! The byte order in which the reader reads the control word of an ED that
//! the kernel builds.

use cellgov_mem::{
    ByteRange, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, PageSize, Region, RegisterWord,
};
use cellgov_ps3_abi::hw::ohci::ED_K;

use super::*;

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x2000,
};

const HCCA_BUS: u32 = 0xC000_0000;

/// The control word that the kernel writes to each ED of its schedule
/// [OFW-4.93 lv2_kernel a:0x800000000024EB44].
const KERNEL_ED_CONTROL: u32 = 0x0000_4000;

// Each pointer below has the same bytes in both orders, so only the
// control word reads differently in little-endian.
const ED_BUS: u32 = 0xC000_00C0;
const TAIL: u32 = 0x1000_0010;
const HEAD: u32 = 0x2000_0020;

fn put(mem: &mut GuestMemory, bus_address: u32, value: u32) {
    let real = WINDOW.real + u64::from(bus_address) - WINDOW.bus_address;
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    mem.apply_commit(range, &value.to_be_bytes()).unwrap();
}

/// A schedule whose entry 0 reaches one ED with the kernel's control word
/// and HeadP unequal to TailP.
fn schedule() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    put(&mut mem, HCCA_BUS, ED_BUS);
    put(&mut mem, ED_BUS, KERNEL_ED_CONTROL);
    put(&mut mem, ED_BUS + 4, TAIL);
    put(&mut mem, ED_BUS + 8, HEAD);
    put(&mut mem, ED_BUS + 12, 0);
    mem
}

#[test]
fn the_kernel_ed_control_word_skips_an_ed_with_a_pending_td() {
    assert_eq!(KERNEL_ED_CONTROL, ED_K);
    let mem = schedule();
    let memory = CompanionMemory {
        dma: mem.dma_view(),
        bus: 1,
        device: 1,
    };
    let read = walk_periodic(RegisterWord::known(HCCA_BUS), memory).unwrap();
    assert_eq!(read.len(), 32 + 4);
}
