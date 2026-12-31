use cellgov_ps3_abi::hw::ppu_supervisor::MSR_DR;
use cellgov_ps3_abi::lv1::call::{GPU_MEMORY_ALLOCATE, GPU_OPEN};

use super::device_mmio::access_program;
use super::page_table::{hypercall, li, lis, mr, ori, send_r8, STOP_CALL};
use super::*;

/// The value that the program stores.
const VALUE: u32 = 0x5A5A;

/// A program that allocates all the local memory that a partition can have,
/// and maps the page at `high` << 16 | `low` of it. The program then:
/// 1. stores [`VALUE`] at offset 0x10 of the page, with data translation on;
/// 2. makes a hypercall, so the store commits;
/// 3. sends the doublewords at 0x10 and at 0x18 of the page to the console.
fn program(high: u32, low: u32) -> Vec<u32> {
    let mut map = vec![li(3, 0)];
    map.extend(hypercall(GPU_OPEN));
    map.extend([lis(3, 0xFE0), li(4, 0), li(5, 0), li(6, 0), li(7, 0)]);
    map.extend(hypercall(GPU_MEMORY_ALLOCATE));
    // addis r4, r5, high.
    map.extend([0x3C00_0000 | (4 << 21) | (5 << 16) | high, ori(4, 4, low)]);
    let (mut code, at) = access_program(&map, 0, 0);
    code.truncate(at);

    // mtmsrd and isync, with the MSR in the register.
    let set_msr = |rs: u32| [0x7C00_0164 | (rs << 21), 0x4C00_012C];
    // std and ld of a register at an offset of the data page.
    let std = |rs: u32, at: u32| 0xF800_0000 | (rs << 21) | (20 << 16) | at;
    let ld = |rt: u32, at: u32| 0xE800_0000 | (rt << 21) | (20 << 16) | at;
    // A hypercall clears r8 and r9. So r23 keeps the MSR of the program's
    // real mode, and r22 the MSR with data translation on.
    code.extend([mr(23, 8), ori(22, 8, MSR_DR as u32)]);
    code.extend([li(10, VALUE), std(10, 0x10)]);
    code.extend(set_msr(23));
    code.push(li(8, 0));
    code.extend(send_r8());
    code.extend(set_msr(22));
    code.extend([ld(24, 0x10), ld(25, 0x18)]);
    code.extend(set_msr(23));
    for register in [24, 25] {
        code.push(mr(8, register));
        code.extend(send_r8());
    }
    code.extend(hypercall(STOP_CALL));
    code
}

#[test]
fn a_guest_load_gives_the_stored_value_at_each_end_of_the_allocatable_local_memory() {
    for (high, low) in [(0, 0), (0xFDF, 0xF000)] {
        let elf = kernel_elf(&program(high, low));
        let run = run_kernel_from_entry(&elf, "4.93", 10_000).unwrap();
        let sent = [0, u64::from(VALUE), 0].map(u64::to_be_bytes).concat();
        assert_eq!(run.console, sent, "{high:#x}: {:?}", run.stop);
    }
}
