use super::hypercall_ctr_decrement_tests::SC;
use super::hypercall_entry_tests::word;
use super::hypercall_skip_return_tests::{mflr, mtlr, ordinals_with_routine};
use super::hypercall_tests::li;
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_BLR;

fn std(rs: u8, imm: i16) -> u32 {
    word(PpuInstruction::Std { rs, ra: 1, imm })
}

fn ld(rt: u8, imm: i16) -> u32 {
    word(PpuInstruction::Ld { rt, ra: 1, imm })
}

fn add_4(rt: u8) -> u32 {
    word(PpuInstruction::Addi { rt, ra: rt, imm: 4 })
}

/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
#[test]
fn a_return_to_a_stepped_copy_of_lr_spilled_to_a_stack_slot_leaves_every_site_unresolved() {
    let routine = [
        mflr(12),
        add_4(12),
        std(12, 16),
        ld(12, 16),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// The routine spills a stepped copy of LR, moves r1 down by 64 with
/// `stdu`, and loads the copy from 80, the same slot.
///
/// [PPC-Book1 p:43 s:3.3.3] `stdu` stores RS at EA and places EA into RA.
#[test]
fn a_stepped_copy_of_lr_from_a_slot_that_a_move_of_r1_shifted_leaves_every_site_unresolved() {
    let stdu = word(PpuInstruction::Stdu {
        rs: 1,
        ra: 1,
        imm: -64,
    });
    let routine = [
        mflr(12),
        add_4(12),
        std(12, 16),
        stdu,
        ld(12, 80),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
#[test]
fn a_value_from_a_stepped_slot_that_a_constant_overwrote_keeps_the_site_resolved() {
    let routine = [
        mflr(12),
        add_4(12),
        std(12, 16),
        li(11, 0),
        std(11, 16),
        ld(12, 16),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, Some(75))]);
}

/// The stepped copy overwrites the slot of an unstepped copy of LR.
///
/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
#[test]
fn a_return_to_a_slot_that_a_stepped_copy_overwrote_leaves_every_site_unresolved() {
    let addi = word(PpuInstruction::Addi {
        rt: 12,
        ra: 11,
        imm: 4,
    });
    let routine = [
        mflr(11),
        std(11, 16),
        addi,
        std(12, 16),
        ld(11, 16),
        mtlr(11),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// [PPC-Book1 p:37 s:3.3.2] `lwz` loads the word at EA into RT 32:63 and sets RT 0:31 to 0.
#[test]
fn a_return_to_a_part_of_a_stepped_copy_of_lr_leaves_every_site_unresolved() {
    let lwz = word(PpuInstruction::Lwz {
        rt: 12,
        ra: 1,
        imm: 20,
    });
    let routine = [mflr(12), add_4(12), std(12, 16), lwz, mtlr(12), PPC_BLR];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

fn stw(rs: u8, imm: i16) -> u32 {
    word(PpuInstruction::Stw { rs, ra: 1, imm })
}

/// [PPC-Book1 p:42 s:3.3.3] `stw` stores RS 32:63 into the word at EA.
#[test]
fn a_return_to_a_stepped_slot_that_a_store_wrote_in_part_leaves_every_site_unresolved() {
    let routine = [
        mflr(12),
        add_4(12),
        std(12, 16),
        li(11, 0),
        stw(11, 16),
        ld(12, 16),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// [PPC-Book1 p:42 s:3.3.3] `stw` stores RS 32:63 into the word at EA.
#[test]
fn a_return_to_a_stepped_slot_whose_low_order_half_a_store_overwrote_leaves_every_site_unresolved()
{
    let routine = [
        mflr(12),
        add_4(12),
        std(12, 16),
        li(11, 0),
        stw(11, 20),
        ld(12, 16),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
#[test]
fn a_return_to_a_stepped_slot_that_a_store_to_another_slot_left_whole_leaves_every_site_unresolved()
{
    let routine = [
        mflr(12),
        add_4(12),
        std(12, 16),
        std(11, 32),
        ld(12, 16),
        add_4(12),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// [PPC-Book1 p:42 s:3.3.3] `stw` stores RS 32:63 into the word at EA.
#[test]
fn a_load_that_ends_where_a_part_of_a_stepped_copy_of_lr_starts_keeps_the_site_resolved() {
    let routine = [
        mflr(12),
        add_4(12),
        std(12, 16),
        li(11, 0),
        stw(11, 16),
        ld(12, 12),
        add_4(12),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, Some(75))]);
}

/// [PPC-Book1 p:42 s:3.3.3] `stw` stores RS 32:63 into the word at EA.
#[test]
fn a_load_that_starts_where_a_part_of_a_stepped_copy_of_lr_ends_keeps_the_site_resolved() {
    let routine = [
        mflr(12),
        add_4(12),
        std(12, 16),
        li(11, 0),
        stw(11, 20),
        ld(12, 20),
        add_4(12),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, Some(75))]);
}

/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
#[test]
fn a_load_from_a_slot_apart_from_a_stepped_copy_of_lr_keeps_the_site_resolved() {
    let routine = [
        mflr(12),
        add_4(12),
        std(12, 16),
        ld(12, 40),
        add_4(12),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, Some(75))]);
}

/// One path of a `beq` reaches the `addi` that steps r12. The other path
/// jumps over it. The paths join at the spill. There r12 is a copy of LR
/// on one path and a stepped copy on the other.
///
/// [PPC-Book1 p:24 s:2.4] `b` and `bc` reach CIA + EXTS(displacement), or EXTS(displacement) when AA = 1.
#[test]
fn a_return_to_a_slot_filled_from_a_register_that_is_a_copy_on_one_path_and_stepped_on_the_other_leaves_every_site_unresolved(
) {
    let beq = word(PpuInstruction::Bc {
        bo: 0b01100,
        bi: 2,
        offset: 12,
        aa: false,
        link: false,
    });
    let jump_to_spill = word(PpuInstruction::B {
        offset: 12,
        aa: false,
        link: false,
    });
    let routine = [
        mflr(12),
        beq,
        jump_to_spill,
        li(11, 0),
        add_4(12),
        std(12, 16),
        ld(12, 16),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// A store to the slot at 32 leaves the stepped slot at 16 whole, so a
/// load of the slot at 24 takes no byte of it.
///
/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
#[test]
fn a_load_from_the_slot_beside_a_stepped_copy_of_lr_that_a_store_left_whole_keeps_the_site_resolved(
) {
    let routine = [
        mflr(12),
        add_4(12),
        std(12, 16),
        std(11, 32),
        ld(12, 24),
        add_4(12),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, Some(75))]);
}
