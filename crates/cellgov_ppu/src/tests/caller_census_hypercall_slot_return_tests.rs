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
fn a_return_to_a_stepped_copy_of_lr_from_a_stack_slot_leaves_every_site_unresolved() {
    let routine = [
        mflr(12),
        std(12, 16),
        ld(12, 16),
        add_4(12),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// The routine saves a copy of LR, moves r1 down by 64 with `stdu`, and
/// loads the copy from 80, the same slot, before it steps it.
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
        std(12, 16),
        stdu,
        ld(12, 80),
        add_4(12),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// [PPC-Book1 p:37 s:3.3.2] `lwz` loads the word at EA into RT 32:63 and sets RT 0:31 to 0.
#[test]
fn a_return_to_a_part_of_a_copy_of_lr_from_a_stack_slot_leaves_every_site_unresolved() {
    let lwz = word(PpuInstruction::Lwz {
        rt: 12,
        ra: 1,
        imm: 20,
    });
    let routine = [mflr(12), std(12, 16), lwz, mtlr(12), PPC_BLR];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
#[test]
fn a_return_to_an_unstepped_copy_of_lr_from_a_stack_slot_keeps_the_site_resolved() {
    let routine = [mflr(0), std(0, 16), ld(0, 16), mtlr(0), PPC_BLR];
    assert_eq!(ordinals_with_routine(&routine), [(SC, Some(75))]);
}

/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
#[test]
fn a_stepped_value_from_a_slot_that_a_constant_overwrote_keeps_the_site_resolved() {
    let routine = [
        mflr(12),
        std(12, 16),
        li(11, 0),
        std(11, 16),
        ld(12, 16),
        add_4(12),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, Some(75))]);
}

fn stw(rs: u8, imm: i16) -> u32 {
    word(PpuInstruction::Stw { rs, ra: 1, imm })
}

/// [PPC-Book1 p:42 s:3.3.3] `stw` stores RS 32:63 into the word at EA.
#[test]
fn a_return_to_a_slot_that_a_store_wrote_in_part_leaves_every_site_unresolved() {
    let routine = [
        mflr(12),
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
fn a_return_to_a_slot_that_a_narrower_copy_overlaps_leaves_every_site_unresolved() {
    let routine = [
        mflr(12),
        std(12, 16),
        stw(12, 16),
        ld(12, 16),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
#[test]
fn a_return_to_an_unstepped_copy_of_lr_that_a_store_to_another_slot_left_whole_keeps_the_site_resolved(
) {
    let routine = [
        mflr(0),
        std(0, 16),
        std(11, 32),
        ld(0, 16),
        mtlr(0),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, Some(75))]);
}

/// [PPC-Book1 p:42 s:3.3.3] `stw` stores RS 32:63 into the word at EA.
#[test]
fn a_return_to_a_slot_whose_low_order_half_a_store_overwrote_leaves_every_site_unresolved() {
    let routine = [
        mflr(12),
        std(12, 16),
        li(11, 0),
        stw(11, 20),
        ld(12, 16),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// [PPC-Book1 p:42 s:3.3.3] `stw` stores RS 32:63 into the word at EA.
#[test]
fn a_load_that_ends_where_a_part_of_a_copy_of_lr_starts_keeps_the_site_resolved() {
    let routine = [
        mflr(12),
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
fn a_load_that_starts_where_a_part_of_a_copy_of_lr_ends_keeps_the_site_resolved() {
    let routine = [
        mflr(12),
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

/// [PPC-Book1 p:42 s:3.3.3] `stw` stores RS 32:63 into the word at EA.
/// [PPC-Book1 p:37 s:3.3.2] `lwz` loads the word at EA into RT 32:63 and sets RT 0:31 to 0.
#[test]
fn a_return_to_a_word_copy_of_lr_from_a_stack_slot_leaves_every_site_unresolved() {
    let lwz = word(PpuInstruction::Lwz {
        rt: 12,
        ra: 1,
        imm: 16,
    });
    let routine = [mflr(12), stw(12, 16), lwz, mtlr(12), PPC_BLR];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}

/// The routine saves a copy of LR, then writes r1 with a value that the
/// scan does not know. The slot at 16 from the new r1 is not tied to the
/// saved copy, so the value that it loads back and steps is not a copy.
///
/// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
#[test]
fn a_stepped_value_from_a_slot_after_r1_took_an_unknown_value_keeps_the_site_resolved() {
    let mr_r1 = word(PpuInstruction::Or {
        ra: 1,
        rs: 3,
        rb: 3,
        rc: false,
    });
    let routine = [
        mflr(12),
        std(12, 16),
        mr_r1,
        ld(12, 16),
        add_4(12),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, Some(75))]);
}

/// The routine saves a copy of LR. A `beq` takes one path to a store of a
/// constant word over the high-order half of the slot, and the other path
/// jumps over it. The paths join at the load, where the slots of the two
/// paths overlap, so the doubleword is not the return point on the path
/// through the store.
///
/// [PPC-Book1 p:24 s:2.4] `b` and `bc` reach CIA + EXTS(displacement), or EXTS(displacement) when AA = 1.
/// [PPC-Book1 p:42 s:3.3.3] `stw` stores RS 32:63 into the word at EA.
#[test]
fn a_return_to_a_slot_that_a_branched_path_wrote_in_part_leaves_every_site_unresolved() {
    let beq = word(PpuInstruction::Bc {
        bo: 0b01100,
        bi: 2,
        offset: 8,
        aa: false,
        link: false,
    });
    let jump_to_load = word(PpuInstruction::B {
        offset: 12,
        aa: false,
        link: false,
    });
    let routine = [
        mflr(12),
        std(12, 16),
        beq,
        jump_to_load,
        li(11, 0),
        stw(11, 16),
        ld(12, 16),
        mtlr(12),
        PPC_BLR,
    ];
    assert_eq!(ordinals_with_routine(&routine), [(SC, None)]);
}
