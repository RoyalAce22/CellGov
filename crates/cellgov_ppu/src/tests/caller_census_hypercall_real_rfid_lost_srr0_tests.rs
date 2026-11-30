use super::hypercall_entry_tests::{code, ordinals, pointers, word, Segment};
use super::hypercall_real_mode_switch_tests::{lis_sf, mtspr, RFID};
use super::hypercall_tests::{b, li, NOP};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_SC_1;
use cellgov_ps3_abi::hw::ppu_supervisor::{SPR_SRR0, SPR_SRR1};

/// The address of the first window below 4 GiB: `li r11,75; nop; sc; b .`.
const WINDOW: u64 = 0x3000;

/// The address of the stub that runs the `rfid`.
const STUB: u64 = 0x6000;

/// The address of a window below 4 GiB that no path enters:
/// `li r11,77; sc`.
const QUIET: u64 = 0x5100;

/// The number of paths that bring a different constant in r3 to the join
/// of [`lost_srr0`]: one more than the join keeps before its bound rises.
const PATHS: u64 = 17;

/// The windows at [`WINDOW`], one after the other, each four words long.
fn windows() -> Segment {
    let words: Vec<u32> = (0..PATHS)
        .flat_map(|_| [li(11, 75), NOP, PPC_SC_1, b(0)])
        .collect();
    code(WINDOW, &words)
}

/// The sites of the windows and of the window at [`QUIET`], by address,
/// with a stub that runs a real-mode `rfid` with an SRR0 that the scan
/// dropped.
///
/// Each path of the stub loads the address of one window in r3 and
/// branches to the join. The join adds 4 to r3 and copies it to SRR0, so
/// the `rfid` can enter the `nop` of each window in real mode. With
/// `through` set, a `b` to the next word makes a second join, which only
/// the join flow reaches. The stub gives SRR1 MSR\[IR\] = 0, with SF when
/// `sf` is set. Code pointers name the first word of each path.
fn lost_srr0(sf: bool, through: bool) -> Vec<(u64, Option<u16>)> {
    let join = STUB + 8 * PATHS;
    let starts: Vec<u64> = (0..PATHS).map(|path| STUB + 8 * path).collect();
    let mut stub = Vec::new();
    for path in 0..PATHS {
        let at = STUB + 8 * path + 4;
        let window = WINDOW + 16 * path;
        stub.push(li(3, i16::try_from(window).expect("a low address")));
        stub.push(b(i32::try_from(join - at).expect("a near branch")));
    }
    stub.push(word(PpuInstruction::Addi {
        rt: 3,
        ra: 3,
        imm: 4,
    }));
    stub.push(mtspr(SPR_SRR0, 3));
    if through {
        stub.push(b(4));
    }
    stub.push(if sf { lis_sf(5) } else { li(5, 0) });
    stub.extend([mtspr(SPR_SRR1, 5), RFID]);
    let quiet = code(QUIET, &[li(11, 77), PPC_SC_1]);
    let segments = [code(STUB, &stub), windows(), quiet, pointers(&starts)];
    let mut sites = ordinals(0, &segments);
    sites.sort_unstable();
    sites
}

/// The `rfid` takes a lost SRR0 in real mode, so the bound of the join of
/// r3 rises and the join keeps each window's address. The join's `addi`
/// then names the real address of each window's `nop`. So each window's
/// `sc` is unresolved, and the `sc` at [`QUIET`] keeps r11 = 77.
///
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0 under the new MSR.
#[test]
fn a_real_mode_rfid_to_an_srr0_that_the_join_dropped_leaves_only_the_window_sites_unresolved() {
    let mut expected: Vec<(u64, Option<u16>)> = (0..PATHS)
        .map(|path| (WINDOW + 16 * path + 8, None))
        .collect();
    expected.push((QUIET + 4, Some(77)));
    for (sf, through) in [(false, false), (true, false), (false, true), (true, true)] {
        assert_eq!(
            lost_srr0(sf, through),
            expected,
            "SF {sf}, through {through}"
        );
    }
}
