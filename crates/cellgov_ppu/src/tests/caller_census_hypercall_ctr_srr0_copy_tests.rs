use super::hypercall_constant_join_tests::{
    build, mtctr, sites, skip, EVERY_UNRESOLVED, NOWHERE, WINDOW_RESOLVED,
};
use super::hypercall_ctr_copy_tests::mfctr;
use super::hypercall_ctr_decrement_tests::{bc, quiet, window, VECTOR};
use super::hypercall_entry_tests::{code, elf, ordinals, word, Segment};
use super::hypercall_real_mode_switch_tests::{mtspr, RFID};
use super::hypercall_tests::{li, KERNEL};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_BLR;
use cellgov_ps3_abi::hw::ppu_supervisor::{
    MSR_IR, SPR_HSRR0, SPR_HSRR1, SPR_SPRG0, SPR_SRR0, SPR_SRR1,
};

/// `hrfid`, primary opcode 19 with extended opcode 274.
const HRFID: u32 = (19 << 26) | (274 << 1);

/// `lis r3,0; ori r3,r3,0x5000; mtctr r3`, then `bdnz $+4` when `lost` is
/// set, then `mfctr r4`, then `tail`.
///
/// The scan cannot prove the CTR of the taken path of the `bdnz`, and no
/// GPR holds a lost mark. Without the `bdnz`, r4 holds a copy of the
/// constant 0x5000.
///
/// [PPC-Book1 p:20 s:2.4.1] BO 1a00t decrements CTR, then branches if CTR M:63 is not 0, with M = 0 in 64-bit mode and M = 32 in 32-bit mode.
/// [PPC-Book1 p:82 s:3.3.13] `mfctr`, a form of `mfspr`, copies CTR into RT.
fn copy_in_r4(lost: bool, tail: &[u32]) -> Vec<u32> {
    let mut words = build(3, NOWHERE).to_vec();
    words.push(mtctr(3));
    if lost {
        words.push(bc(0b10000, 4));
    }
    words.push(mfctr(4));
    words.extend_from_slice(tail);
    words
}

/// The ordinals when the code at [`VECTOR`] runs [`copy_in_r4`] with
/// `lost`, moves r4 into `srr0`, moves MSR\[IR\] into `srr1` and runs
/// `exit`.
///
/// [PPC-Book1 p:81 s:3.3.13] `mtspr` copies RS into the SPR that its SPR field names.
fn exit_through(lost: bool, srr0: u16, srr1: u16, exit: u32) -> Vec<(u64, Option<u16>)> {
    let msr = li(5, i16::try_from(MSR_IR).expect("a low MSR bit"));
    let words = copy_in_r4(lost, &[mtspr(srr0, 4), msr, mtspr(srr1, 5), exit]);
    sites(VECTOR, &words)
}

/// The window's `sc` and the quiet `sc`, each unresolved.
fn every_unresolved() -> Vec<(u64, Option<u16>)> {
    EVERY_UNRESOLVED.to_vec()
}

/// [PPC-Book3 p:13 s:2.3] `rfid` fetches the next instruction from SRR0 under the MSR that SRR1 gives.
#[test]
fn an_rfid_of_a_ctr_copy_moved_into_srr0_leaves_every_site_unresolved() {
    assert_eq!(
        exit_through(true, SPR_SRR0, SPR_SRR1, RFID),
        every_unresolved()
    );
    assert_eq!(
        exit_through(false, SPR_SRR0, SPR_SRR1, RFID),
        every_unresolved()
    );
}

/// The copy goes into SPRG0, and no word writes SRR0, so the `rfid`
/// takes no copy of CTR.
///
/// [PPC-Book3 p:13 s:2.3] `rfid` fetches the next instruction from SRR0 under the MSR that SRR1 gives.
#[test]
fn an_rfid_after_a_ctr_copy_moved_into_sprg0_keeps_the_sites_resolved() {
    assert_eq!(
        exit_through(true, SPR_SPRG0, SPR_SRR1, RFID),
        WINDOW_RESOLVED.to_vec()
    );
}

/// A later `mtspr` of SRR0 from r7, which holds no copy and no constant,
/// replaces the copy, so the `rfid` takes no copy of CTR.
///
/// [PPC-Book3 p:19 s:3.4] `mtspr` is primary opcode 31 with extended opcode 467, RS in bits 6:10 and the SPR number in bits 11:20 with its halves swapped.
/// [PPC-Book3 p:13 s:2.3] `rfid` fetches the next instruction from SRR0 under the MSR that SRR1 gives.
#[test]
fn an_rfid_after_a_later_mtspr_replaced_the_ctr_copy_in_srr0_keeps_the_sites_resolved() {
    let msr = li(5, i16::try_from(MSR_IR).expect("a low MSR bit"));
    let replaced = copy_in_r4(
        true,
        &[
            mtspr(SPR_SRR0, 4),
            mtspr(SPR_SRR0, 7),
            msr,
            mtspr(SPR_SRR1, 5),
            RFID,
        ],
    );
    assert_eq!(sites(VECTOR, &replaced), WINDOW_RESOLVED.to_vec());
    let kept = copy_in_r4(
        true,
        &[
            mtspr(SPR_SRR0, 4),
            mtspr(SPR_SRR0, 4),
            msr,
            mtspr(SPR_SRR1, 5),
            RFID,
        ],
    );
    assert_eq!(sites(VECTOR, &kept), every_unresolved());
}

/// The `blt` skips the move of the copy into SRR0 on its taken path, and
/// the fall-through path brings the copy to the join word. Then a `b`
/// skips the move on the fall-through path, and the taken path of the
/// `blt` brings the copy.
///
/// [PPC-Book1 p:20 s:2.4.1] BO 011at branches if the CR bit is 1 and does not decrement CTR.
/// [PPC-Book1 p:24 s:2.4] `b` and `bc` reach CIA + EXTS(displacement), or EXTS(displacement) when AA = 1.
/// [PPC-Book3 p:13 s:2.3] `rfid` fetches the next instruction from SRR0 under the MSR that SRR1 gives.
#[test]
fn an_rfid_after_a_join_with_a_path_that_moved_a_ctr_copy_into_srr0_leaves_every_site_unresolved() {
    let msr = li(5, i16::try_from(MSR_IR).expect("a low MSR bit"));
    let exit = [msr, mtspr(SPR_SRR1, 5), RFID];
    let over_move = word(PpuInstruction::B {
        offset: 8,
        aa: false,
        link: false,
    });
    let mut brought_by_fall_through = vec![skip(1), mtspr(SPR_SRR0, 4)];
    brought_by_fall_through.extend(exit);
    let words = copy_in_r4(true, &brought_by_fall_through);
    assert_eq!(sites(VECTOR, &words), every_unresolved());
    let mut brought_by_taken_path = vec![skip(1), over_move, mtspr(SPR_SRR0, 4)];
    brought_by_taken_path.extend(exit);
    let words = copy_in_r4(true, &brought_by_taken_path);
    assert_eq!(sites(VECTOR, &words), every_unresolved());
}

/// The kernel address of the routine that the caller at [`VECTOR`] calls.
const ROUTINE: u64 = KERNEL + 0x7000;

/// The segments when the caller at [`VECTOR`] runs `before`, then
/// `bl ROUTINE`, then `after`, and the routine runs `body`.
///
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
fn routine_segments(before: &[u32], after: &[u32], body: &[u32]) -> [Segment; 4] {
    let mut caller = before.to_vec();
    let at = VECTOR + 4 * u64::try_from(caller.len()).expect("in reach");
    let offset = i32::try_from(ROUTINE.wrapping_sub(at).cast_signed()).expect("in reach");
    caller.push(word(PpuInstruction::B {
        offset,
        aa: false,
        link: true,
    }));
    caller.extend_from_slice(after);
    [
        code(VECTOR, &caller),
        window(&[]),
        quiet(),
        code(ROUTINE, body),
    ]
}

/// The ordinals of [`routine_segments`].
fn with_routine(before: &[u32], after: &[u32], body: &[u32]) -> Vec<(u64, Option<u16>)> {
    ordinals(0, &routine_segments(before, after, body))
}

/// The address of each `bcctr`, `bclr`, `rfid` or `hrfid` whose target
/// the scan of [`routine_segments`] loses.
fn lost_with_routine(before: &[u32], after: &[u32], body: &[u32]) -> Vec<u64> {
    let segments = routine_segments(before, after, body);
    hypercall_losses(&elf(0, &segments))
        .expect("the ELF scans")
        .lost_targets
}

/// `li r5,MSR_IR; mtsrr1 r5; rfid`.
fn rfid_with_ir() -> [u32; 3] {
    let msr = li(5, i16::try_from(MSR_IR).expect("a low MSR bit"));
    [msr, mtspr(SPR_SRR1, 5), RFID]
}

/// The routine moves a copy of its lost CTR into SRR0 and returns, and
/// the caller runs `rfid`. Without the move, SRR0 holds no copy.
///
/// [PPC-Book1 p:25 s:2.4] `bclr` branches to LR 0:61 || 0b00.
/// [PPC-Book3 p:13 s:2.3] `rfid` fetches the next instruction from SRR0 under the MSR that SRR1 gives.
#[test]
fn an_rfid_after_a_routine_moved_a_ctr_copy_into_srr0_leaves_every_site_unresolved() {
    let moved = copy_in_r4(true, &[mtspr(SPR_SRR0, 4), PPC_BLR]);
    assert_eq!(
        with_routine(&[], &rfid_with_ir(), &moved),
        every_unresolved()
    );
    let kept = copy_in_r4(true, &[PPC_BLR]);
    assert_eq!(
        with_routine(&[], &rfid_with_ir(), &kept),
        WINDOW_RESOLVED.to_vec()
    );
}

/// The caller moves a copy of its lost CTR into SRR0 before the call,
/// and the routine runs `rfid`.
///
/// [PPC-Book3 p:13 s:2.3] `rfid` fetches the next instruction from SRR0 under the MSR that SRR1 gives.
#[test]
fn an_rfid_in_a_routine_after_the_caller_moved_a_ctr_copy_into_srr0_leaves_every_site_unresolved() {
    let moved = copy_in_r4(true, &[mtspr(SPR_SRR0, 4)]);
    assert_eq!(
        with_routine(&moved, &[PPC_BLR], &rfid_with_ir()),
        every_unresolved()
    );
}

/// [PPC-Book3 p:13 s:2.3] `hrfid` sets NIA to HSRR0 0:61 || 0b00 and loads the MSR from HSRR1.
#[test]
fn an_hrfid_of_a_ctr_copy_moved_into_hsrr0_leaves_every_site_unresolved() {
    assert_eq!(
        exit_through(true, SPR_HSRR0, SPR_HSRR1, HRFID),
        every_unresolved()
    );
}

/// `li r5,MSR_IR; mtspr HSRR1,r5; hrfid`.
fn hrfid_with_ir() -> [u32; 3] {
    let msr = li(5, i16::try_from(MSR_IR).expect("a low MSR bit"));
    [msr, mtspr(SPR_HSRR1, 5), HRFID]
}

/// The routine moves a copy of its lost CTR into HSRR0 and returns, and
/// the caller runs `hrfid`, which is the third word after the call. Without
/// the move, HSRR0 holds no copy and the scan loses no `hrfid`.
///
/// [PPC-Book1 p:25 s:2.4] `bclr` branches to LR 0:61 || 0b00.
/// [PPC-Book3 p:13 s:2.3] `hrfid` sets NIA to HSRR0 0:61 || 0b00 and loads the MSR from HSRR1.
#[test]
fn an_hrfid_after_a_routine_moved_a_ctr_copy_into_hsrr0_is_lost() {
    let moved = copy_in_r4(true, &[mtspr(SPR_HSRR0, 4), PPC_BLR]);
    let hrfid = VECTOR + 12;
    assert_eq!(lost_with_routine(&[], &hrfid_with_ir(), &moved), [hrfid]);
    let kept = copy_in_r4(true, &[PPC_BLR]);
    assert!(lost_with_routine(&[], &hrfid_with_ir(), &kept).is_empty());
}

/// The caller moves a copy of its lost CTR into HSRR0 before the call,
/// and the routine runs `hrfid`, at its third word. Without the move,
/// HSRR0 holds no copy and the scan loses no `hrfid`.
///
/// [PPC-Book3 p:13 s:2.3] `hrfid` sets NIA to HSRR0 0:61 || 0b00 and loads the MSR from HSRR1.
#[test]
fn an_hrfid_in_a_routine_after_the_caller_moved_a_ctr_copy_into_hsrr0_is_lost() {
    let moved = copy_in_r4(true, &[mtspr(SPR_HSRR0, 4)]);
    let hrfid = ROUTINE + 8;
    assert_eq!(
        lost_with_routine(&moved, &[PPC_BLR], &hrfid_with_ir()),
        [hrfid]
    );
    let kept = copy_in_r4(true, &[]);
    assert!(lost_with_routine(&kept, &[PPC_BLR], &hrfid_with_ir()).is_empty());
}
