use super::hypercall_ctr_copy_tests::{after_bdnz_falls_through, call, copy_stub, mfctr, mtctr};
use super::hypercall_ctr_decrement_tests::QUIET_SC;
use super::hypercall_ctr_stack_copy_tests::{after_a_load_of_part_of_a_copy, RESOLVED, UNRESOLVED};
use super::hypercall_ctr_virtual_tests::sites;
use super::hypercall_entry_tests::word;
use super::*;

/// `mr ra,rs`, as `or ra,rs,rs`.
fn mr(ra: u8, rs: u8) -> u32 {
    word(PpuInstruction::Or {
        ra,
        rs,
        rb: rs,
        rc: false,
    })
}

/// `std rs,imm(ra)`.
fn std(rs: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Std { rs, ra, imm })
}

/// `ld rt,imm(ra)`.
fn ld(rt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Ld { rt, ra, imm })
}

/// `lwz rt,imm(ra)`.
fn lwz(rt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Lwz { rt, ra, imm })
}

/// `stw rs,imm(ra)`.
fn stw(rs: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Stw { rs, ra, imm })
}

/// `lhz rt,imm(ra)`.
fn lhz(rt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Lhz { rt, ra, imm })
}

/// `addi rt,ra,imm`, or `li rt,imm` when `ra` is 0.
fn addi(rt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Addi { rt, ra, imm })
}

/// `addis rt,ra,imm`.
fn addis(rt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Addis { rt, ra, imm })
}

/// `stdu rs,imm(ra)`.
fn stdu(rs: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Stdu { rs, ra, imm })
}

/// `stdux rs,ra,rb`.
fn stdux(rs: u8, ra: u8, rb: u8) -> u32 {
    word(PpuInstruction::Stdux { rs, ra, rb })
}

/// `ldx rt,ra,rb`.
fn ldx(rt: u8, ra: u8, rb: u8) -> u32 {
    word(PpuInstruction::Ldx { rt, ra, rb })
}

/// `stdx rs,ra,rb`.
fn stdx(rs: u8, ra: u8, rb: u8) -> u32 {
    word(PpuInstruction::Stdx { rs, ra, rb })
}

/// `lfd frt,imm(ra)`.
fn lfd(frt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Lfd { frt, ra, imm })
}

/// `stswi rs,ra,nb`.
fn stswi(rs: u8, ra: u8, nb: u8) -> u32 {
    word(PpuInstruction::Stswi { rs, ra, nb })
}

/// `lswi rt,ra,nb`.
fn lswi(rt: u8, ra: u8, nb: u8) -> u32 {
    word(PpuInstruction::Lswi { rt, ra, nb })
}

/// `lq rt,dq(ra)`, which decode gives as a privileged word.
pub(super) fn lq(rt: u8, ra: u8, dq: i16) -> u32 {
    56 << 26 | u32::from(rt) << 21 | u32::from(ra) << 16 | u32::from(dq as u16) & 0xFFF0
}

/// `stq rs,ds(ra)`, which decode gives as a privileged word.
pub(super) fn stq(rs: u8, ra: u8, ds: i16) -> u32 {
    62 << 26 | u32::from(rs) << 21 | u32::from(ra) << 16 | u32::from(ds as u16) & 0xFFFC | 2
}

/// The sites when a stub copies a CTR that a call leaves at any value
/// into r0, runs `between`, and moves r0 into CTR.
fn after_a_call_copies_ctr(between: &[u32]) -> Vec<(u64, Option<u16>)> {
    let mut words = vec![call(), mfctr(0)];
    words.extend_from_slice(between);
    words.push(mtctr(0));
    sites(vec![copy_stub(&words)])
}

/// The stores through r31 write no copy of CTR, and the loads through
/// r9 and r1 replace the copy in r0.
///
/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
#[test]
fn a_store_without_a_copy_of_ctr_and_a_load_through_another_base_keep_each_site_resolved() {
    assert_eq!(
        after_a_call_copies_ctr(&[mr(31, 1), std(4, 31, 16), ld(0, 1, 16)]),
        RESOLVED
    );
    assert_eq!(after_a_call_copies_ctr(&[ld(0, 9, 0)]), RESOLVED);
}

/// The sites when the copy of CTR in r0 goes into memory and back into r0
/// in each way of the table. Each row names the way, the words, and
/// whether a site stays resolved.
///
/// A row that keeps each site resolved loads a doubleword that holds no
/// copy, so the flow places that load apart from the copy.
///
/// A frame pointer near the end of the reach stores the copy past the
/// offsets that a displacement from r1 reaches, and the copy stays there
/// when r1 then moves.
///
/// A store conditional with no reservation leaves the copy in its slot.
/// So does an `stq`, which the PPE does not implement and its error
/// handler need not emulate. An `lq` gives RT the address in the stack
/// that its first doubleword holds, so a store through RT reaches it.
///
/// [PPC-Book3 p:92 s:8.4] `lq` loads the quadword at EA into RT and RT+1, and `stq` stores RS and RS+1 into the quadword at EA.
/// [CBE-Handbook p:738 s:A.2.3.2] The optional Book III words that the PPE implements are `tlbie`, `tlbiel`, `tlbsync` and `mtmsr`.
/// [PPC-Book2 p:25 s:3.3] `stdcx.` stores RS at EA = (RA|0) + (RB) only while a reservation holds, and otherwise leaves storage as it was.
/// [PPC-Book1 p:15 s:1.12.2] An effective address is the sum of an address and a signed offset, so two bases that hold the same address reach the same doubleword.
/// [PPC-Book1 p:39 s:3.3.2] `ld` and `ldx` load the doubleword at EA into RT, with EA = (RA|0) + D or (RA|0) + (RB).
/// [PPC-Book1 p:43 s:3.3.3] `std` and `stdx` store RS into the doubleword at EA, and `stdu` and `stdux` also place EA into RA.
/// [PPC-Book1 p:51 s:3.3.8] `addi` and `addis` add EXTS(SI) or EXTS(SI || 0x0000) to RA, or to 0 when RA is 0.
/// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
/// [PPC-Book1 p:108 s:4.6.3] `stfdx` stores FRS into the doubleword at EA = (RA|0) + (RB).
/// [AltiVec-PEM p:6-28 s:6.2] `stvx` stores VS into the quadword at EA = ((RA|0) + (RB)) & ~0xF.
#[test]
fn a_copy_of_ctr_through_memory_that_another_base_or_a_moved_r1_reaches_comes_back_only_from_its_slot(
) {
    let stfdx = word(PpuInstruction::Stfdx {
        frs: 1,
        ra: 1,
        rb: 9,
    });
    let stvx = word(PpuInstruction::Stvx {
        vs: 0,
        ra: 1,
        rb: 9,
    });
    let stdcx = word(PpuInstruction::Stdcx {
        rs: 3,
        ra: 0,
        rb: 9,
    });
    let ori_r1_r31 = word(PpuInstruction::Ori {
        ra: 1,
        rs: 31,
        imm: 8,
    });
    let sdbrx_of_r31 = word(PpuInstruction::Sdbrx {
        rs: 31,
        ra: 0,
        rb: 10,
    });
    type Row = (&'static str, Vec<u32>, [(u64, Option<u16>); 2]);
    let rows: [Row; 32] = [
        (
            "a back chain load of r1",
            vec![stdu(1, 1, -112), std(0, 1, 128), ld(1, 1, 0), ld(0, 1, 16)],
            UNRESOLVED,
        ),
        (
            "a back chain load of r1 and another slot",
            vec![std(0, 1, 24), stdu(1, 1, -112), ld(1, 1, 0), ld(0, 1, 16)],
            RESOLVED,
        ),
        (
            "a byte-reversed store of a frame pointer",
            vec![
                mr(31, 1),
                mr(10, 1),
                sdbrx_of_r31,
                ld(9, 1, 0),
                std(0, 9, 8),
                ld(0, 1, 8),
            ],
            RESOLVED,
        ),
        (
            "a frame pointer near the end of the reach",
            vec![
                addi(31, 1, 0x7000),
                std(0, 31, 0x2000),
                stdu(1, 1, -112),
                ld(0, 31, 0x2000),
            ],
            UNRESOLVED,
        ),
        (
            "a frame pointer plus a constant",
            vec![addi(31, 1, 8), std(0, 31, 8), ld(0, 1, 16)],
            UNRESOLVED,
        ),
        (
            "a frame pointer plus a constant out of reach",
            vec![addis(31, 1, 1), std(0, 31, 0), ld(0, 1, 16)],
            UNRESOLVED,
        ),
        (
            "a frame pointer that loads",
            vec![std(0, 1, 16), mr(31, 1), ld(0, 31, 16)],
            UNRESOLVED,
        ),
        (
            "a frame pointer that restores r1",
            vec![
                mr(31, 1),
                stdu(1, 1, -112),
                std(0, 1, 128),
                mr(1, 31),
                ld(0, 1, 16),
            ],
            UNRESOLVED,
        ),
        (
            "a frame pointer that restores r1 and another slot",
            vec![
                std(0, 1, 24),
                mr(31, 1),
                stdu(1, 1, -112),
                mr(1, 31),
                ld(0, 1, 16),
            ],
            RESOLVED,
        ),
        (
            "a frame pointer that stores",
            vec![mr(31, 1), std(0, 31, 16), ld(0, 1, 16)],
            UNRESOLVED,
        ),
        (
            "a frame pointer that updates",
            vec![mr(31, 1), stdu(9, 31, 16), std(0, 31, 8), ld(0, 1, 16)],
            RESOLVED,
        ),
        (
            "a quadword load of a frame pointer into its first GPR",
            vec![
                addi(9, 1, 32),
                std(9, 1, 16),
                lq(8, 1, 16),
                std(0, 8, 0),
                ld(0, 1, 32),
            ],
            UNRESOLVED,
        ),
        (
            "a quadword load of the copy",
            vec![std(0, 1, 16), lq(0, 1, 16)],
            UNRESOLVED,
        ),
        (
            "a quadword store of the copy",
            vec![stq(0, 1, 16), ld(0, 1, 16)],
            UNRESOLVED,
        ),
        (
            "a quadword store that can leave the copy",
            vec![std(0, 1, 16), stq(2, 1, 16), ld(0, 1, 16)],
            UNRESOLVED,
        ),
        (
            "a store conditional over the copy",
            vec![std(0, 1, 16), addi(9, 1, 16), stdcx, ld(0, 1, 16)],
            UNRESOLVED,
        ),
        (
            "a word load of a frame pointer",
            vec![
                mr(31, 1),
                std(31, 1, 32),
                lwz(9, 1, 32),
                std(0, 9, 8),
                ld(0, 1, 8),
            ],
            RESOLVED,
        ),
        (
            "a word store of a frame pointer",
            vec![
                mr(31, 1),
                stw(31, 1, 32),
                ld(9, 1, 32),
                std(0, 9, 8),
                ld(0, 1, 8),
            ],
            RESOLVED,
        ),
        (
            "an indexed floating-point store",
            vec![
                std(0, 1, 16),
                lfd(1, 1, 16),
                addi(9, 0, 32),
                stfdx,
                ld(0, 1, 32),
            ],
            UNRESOLVED,
        ),
        (
            "an indexed load",
            vec![std(0, 1, 16), addi(9, 0, 16), ldx(0, 1, 9)],
            UNRESOLVED,
        ),
        (
            "an indexed load at r1",
            vec![std(0, 1, 0), ldx(0, 0, 1)],
            UNRESOLVED,
        ),
        (
            "an indexed load at r1 of another slot",
            vec![std(0, 1, 16), ldx(0, 0, 1)],
            RESOLVED,
        ),
        (
            "an indexed load through GPRs that hold no address",
            vec![std(0, 1, 16), ldx(0, 9, 10)],
            RESOLVED,
        ),
        (
            "an indexed store",
            vec![addi(9, 0, 16), stdx(0, 1, 9), ld(0, 1, 16)],
            UNRESOLVED,
        ),
        (
            "an indexed store and a load below r1",
            vec![addi(9, 0, 16), stdx(0, 1, 9), ld(0, 1, -16)],
            UNRESOLVED,
        ),
        (
            "an indexed vector store",
            vec![
                std(0, 1, 16),
                lfd(1, 1, 16),
                addi(9, 0, 32),
                stvx,
                ld(0, 1, 32),
            ],
            UNRESOLVED,
        ),
        (
            "an r1 that a load gives",
            vec![std(0, 1, 16), ld(1, 1, 8), ld(0, 1, 16)],
            UNRESOLVED,
        ),
        (
            "an r1 that an addi of a frame pointer moves",
            vec![std(0, 1, 16), mr(31, 1), addi(1, 31, -32), ld(0, 1, 16)],
            RESOLVED,
        ),
        (
            "an r1 that an indexed update moves and a back chain load restores",
            vec![std(0, 1, 16), stdux(1, 1, 9), ld(1, 1, 0), ld(0, 1, 16)],
            UNRESOLVED,
        ),
        (
            "an r1 that an ori of a frame pointer moves",
            vec![std(0, 1, 16), mr(31, 1), ori_r1_r31, ld(0, 1, 24)],
            UNRESOLVED,
        ),
        (
            "an r1 that moves out of reach and back",
            vec![std(0, 1, 16), addis(1, 1, 1), addis(1, 1, -1), ld(0, 1, 16)],
            UNRESOLVED,
        ),
        (
            "an r1 that stays and another base",
            vec![std(0, 1, 16), ld(0, 9, 16)],
            RESOLVED,
        ),
    ];
    for (way, between, expected) in rows {
        assert_eq!(after_a_call_copies_ctr(&between), expected, "{way}");
    }
}

/// The copy of 0x8000000000008000 at 16(r1) goes through memory or a call
/// in each way of the table, and comes back as a copy that the scan
/// cannot prove. So the `bctr` leaves both sites unresolved. A copy that
/// the flow dropped would keep the `sc` at 0x8004 resolved, and an exact
/// copy would leave the quiet window resolved.
///
/// A routine at the `bcl` link returns to it with the frame pointer r31
/// moved from 24(r1) to 32(r1). The called routine of a `bl` is out of the
/// image.
///
/// [CBE-Handbook p:733 s:A.2.1] `ldbrx` loads the doubleword at EA into RT in little-endian order.
/// [CBE-Handbook p:734 s:A.2.1] `sdbrx` stores RS into the doubleword at EA in little-endian order.
/// [PPC-Book2 p:20 s:3.2] `dcbz` sets each byte of the block that holds the byte at EA to 0.
/// [CBE-Handbook p:147 s:6.1.6.4] The CBE line that `dcbz` clears is 128 bytes.
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
/// [PPC-Book1 p:25 s:2.4] `bclr` branches to LR 0:61 || 0b00.
/// [PPC-Book1 p:48 s:3.3.6] `lswx` loads the number of bytes that XER 57:63 gives, from EA = (RA|0) + (RB).
/// [PPC-Book1 p:49 s:3.3.6] `stswx` stores the number of bytes that XER 57:63 gives, at EA = (RA|0) + (RB).
/// [AltiVec-PEM p:6-28 s:6.2] `stvx` stores VS into the quadword at EA = ((RA|0) + (RB)) & ~0xF.
#[test]
fn a_built_copy_of_ctr_that_memory_or_a_call_can_change_comes_back_lost() {
    const LOST: [(u64, Option<u16>); 2] = [(0x8004, None), (QUIET_SC, None)];
    let bcl = word(PpuInstruction::Bc {
        bo: 20,
        bi: 31,
        offset: 4,
        aa: false,
        link: true,
    });
    let beqlr = word(PpuInstruction::Bclr {
        bo: 0b01100,
        bi: 2,
        link: false,
    });
    let ldbrx = word(PpuInstruction::Ldbrx {
        rt: 0,
        ra: 0,
        rb: 9,
    });
    let sdbrx = word(PpuInstruction::Sdbrx {
        rs: 0,
        ra: 0,
        rb: 9,
    });
    let dcbz = word(PpuInstruction::Dcbz { ra: 0, rb: 9 });
    let lswx = word(PpuInstruction::Lswx {
        rt: 0,
        ra: 1,
        rb: 9,
    });
    let stswx = word(PpuInstruction::Stswx {
        rs: 0,
        ra: 1,
        rb: 9,
    });
    let lvx = word(PpuInstruction::Lvx {
        vt: 0,
        ra: 0,
        rb: 9,
    });
    let stvx = word(PpuInstruction::Stvx {
        vs: 0,
        ra: 0,
        rb: 9,
    });
    let rows: [(&str, Vec<u32>); 9] = [
        (
            "a byte-reversed load at an exact place",
            vec![addi(9, 1, 16), ldbrx],
        ),
        (
            "a byte-reversed store at an exact place",
            vec![addi(9, 1, 24), sdbrx, ld(0, 1, 24)],
        ),
        (
            "a dcbz over the slot",
            vec![addi(9, 1, 16), dcbz, ld(0, 1, 16)],
        ),
        (
            "a frame pointer across a call",
            vec![mr(31, 1), call(), std(4, 31, 16), ld(0, 1, 16)],
        ),
        (
            "a link to the next word that a routine returns to",
            vec![
                addi(31, 1, 24),
                bcl,
                std(0, 31, 0),
                addi(31, 1, 32),
                beqlr,
                ld(0, 1, 32),
            ],
        ),
        ("a string load indexed through r1", vec![lswx]),
        (
            "a string store indexed through r1",
            vec![stswx, ld(0, 1, 32)],
        ),
        (
            "a vector load of the slot and a vector store",
            vec![addi(9, 1, 16), lvx, addi(9, 1, 32), stvx, ld(0, 1, 32)],
        ),
        (
            "a volatile GPR across a call",
            vec![addi(3, 1, 8), call(), ld(0, 3, 16)],
        ),
    ];
    for (way, between) in rows {
        assert_eq!(
            after_a_load_of_part_of_a_copy(0x8000, 0x8000, &between),
            LOST,
            "{way}"
        );
    }
}

/// The `stfd` writes an FPR over the copy of CTR at 16(r1), so the `ld`
/// loads no copy. The `lfd` reads the slot and leaves the copy there.
///
/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
/// [PPC-Book1 p:108 s:4.6.3] `stfd` stores FRS into the doubleword at EA.
/// [PPC-Book1 p:105 s:4.6.2] `lfd` loads the doubleword at EA into FRT.
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
#[test]
fn a_copy_of_ctr_in_a_slot_goes_with_an_fpr_store_and_stays_through_an_fpr_load() {
    let stfd = word(PpuInstruction::Stfd {
        frs: 1,
        ra: 1,
        imm: 16,
    });
    let lfd = word(PpuInstruction::Lfd {
        frt: 1,
        ra: 1,
        imm: 16,
    });
    assert_eq!(
        after_a_call_copies_ctr(&[std(0, 1, 16), stfd, ld(0, 1, 16)]),
        RESOLVED
    );
    assert_eq!(
        after_a_call_copies_ctr(&[std(0, 1, 16), lfd, ld(0, 1, 16)]),
        UNRESOLVED
    );
}

/// `stswi` stores the low word of r0 at 0(r1), and `lwz` loads it back.
///
/// [PPC-Book1 p:49 s:3.3.6] `stswi` stores n bytes from the low-order words of RS onward, left to right, to EA = (RA|0).
/// [PPC-Book1 p:37 s:3.3.2] `lwz` loads the word at EA into RT 32:63 and sets RT 0:31 to 0.
#[test]
fn a_copy_of_ctr_through_a_string_store_leaves_every_site_unresolved() {
    let between = [stswi(0, 1, 4), lwz(0, 1, 0)];
    assert_eq!(after_a_call_copies_ctr(&between), UNRESOLVED);
}

/// CTR holds 0x8000000000008000. `stswi` of 4 bytes stores its low word
/// 0x00008000 at 0(r1), so the `bctr` reaches address 0x8000.
///
/// [PPC-Book1 p:49 s:3.3.6] `stswi` stores n bytes from the low-order words of RS onward, left to right, to EA = (RA|0).
/// [CBE-Handbook p:45 s:1.3.3] The CBE processor stores the most-significant byte at the lowest address.
/// [PPC-Book1 p:37 s:3.3.2] `lwz` loads the word at EA into RT 32:63 and sets RT 0:31 to 0.
#[test]
fn a_string_store_of_a_word_of_a_built_ctr_enters_that_word() {
    assert_eq!(
        after_a_load_of_part_of_a_copy(0x8000, 0x8000, &[stswi(0, 1, 4), lwz(0, 1, 0)]),
        [(0x8004, None), (QUIET_SC, Some(77))]
    );
}

/// CTR holds 0x8000000000008000. `stswi` of 2 bytes stores the two
/// high-order bytes of its low word, 0x0000, so the `bctr` reaches
/// address 0 and never 0x8000. `stswi` of 3 bytes stores 0x00, 0x00 and
/// 0x80, so the `lhz` at 0(r1) also loads 0.
///
/// [PPC-Book1 p:49 s:3.3.6] `stswi` stores n bytes from the low-order words of RS onward, left to right, to EA = (RA|0).
/// [CBE-Handbook p:45 s:1.3.3] The CBE processor stores the most-significant byte at the lowest address.
/// [PPC-Book1 p:35 s:3.3.2] `lhz` loads the halfword at EA into RT 48:63 and sets RT 0:47 to 0.
#[test]
fn a_string_store_of_part_of_a_word_stores_its_high_order_bytes() {
    for nb in [2, 3] {
        let between = [stswi(0, 1, nb), lhz(0, 1, 0)];
        assert_eq!(
            after_a_load_of_part_of_a_copy(0, 0x8000, &between),
            [(4, None), (QUIET_SC, Some(77))],
            "{nb} bytes"
        );
        assert_eq!(
            after_a_load_of_part_of_a_copy(0x8000, 0x8000, &between),
            [(0x8004, Some(75)), (QUIET_SC, Some(77))],
            "{nb} bytes"
        );
    }
}

/// `lswi` of 8 bytes loads the high word of the copy at 0(r1) into r30
/// and its low word into r31. After a call the copy can hold any CTR, so
/// every site stays unresolved. After the `bdnz` falls through, CTR is 0,
/// so the `bctr` reaches address 0.
///
/// [PPC-Book1 p:48 s:3.3.6] `lswi` loads n bytes from EA = (RA|0) into the low-order words of RT onward, left to right, with GPR 0 after GPR 31, and sets the high-order word and the unfilled bytes to 0.
#[test]
fn a_copy_of_ctr_through_a_string_load_brings_the_copied_ctr_to_the_bctr() {
    let mut words = vec![call(), mfctr(0), std(0, 1, 0), lswi(30, 1, 8), mtctr(31)];
    assert_eq!(sites(vec![copy_stub(&words)]), UNRESOLVED);
    words.splice(0..1, []);
    assert_eq!(
        after_bdnz_falls_through(&words),
        [(4, None), (QUIET_SC, Some(77))]
    );
}

/// CTR holds 0x8000000000008000. `lswi r31,r1,8` loads its high word
/// into r31 and, after GPR 31, its low word 0x00008000 into r0.
///
/// [CBE-Handbook p:45 s:1.3.3] The CBE processor stores the most-significant byte at the lowest address.
/// [PPC-Book1 p:48 s:3.3.6] `lswi` loads n bytes from EA = (RA|0) into the low-order words of RT onward, left to right, with GPR 0 after GPR 31, and sets the high-order word and the unfilled bytes to 0.
#[test]
fn a_string_load_that_wraps_to_r0_loads_the_low_word_of_a_built_ctr_into_r0() {
    assert_eq!(
        after_a_load_of_part_of_a_copy(0x8000, 0x8000, &[std(0, 1, 0), lswi(31, 1, 8)]),
        [(0x8004, None), (QUIET_SC, Some(77))]
    );
}

/// CTR holds 0x8000000000008000. `lswi r25,r1,0` loads 32 bytes into r25
/// through r31 and then r0. So r0 gets the word at 28(r1), which is the
/// low word 0x00008000 of the copy at 24(r1).
///
/// [CBE-Handbook p:45 s:1.3.3] The CBE processor stores the most-significant byte at the lowest address.
/// [PPC-Book1 p:48 s:3.3.6] `lswi` with NB = 0 loads 32 bytes, into the low-order words of RT onward, with GPR 0 after GPR 31.
#[test]
fn a_string_load_with_a_byte_count_of_zero_loads_32_bytes() {
    assert_eq!(
        after_a_load_of_part_of_a_copy(0x8000, 0x8000, &[std(0, 1, 24), lswi(25, 1, 0)]),
        [(0x8004, None), (QUIET_SC, Some(77))]
    );
}

/// CTR holds 0x8000000000008000, so the bytes at 0(r1) are 0x80 and
/// 0x00. `lswi` of 2 bytes puts them at the left of the low word of r0,
/// which gives 0x80000000. No segment holds that address, so the `bctr`
/// reaches neither address 0 nor address 0x8000. `lswi r31,r1,6` loads
/// the high word into r31. It puts the next two bytes, 0x0000, at the
/// left of the low word of r0, so the `bctr` reaches address 0.
///
/// [CBE-Handbook p:45 s:1.3.3] The CBE processor stores the most-significant byte at the lowest address.
/// [PPC-Book1 p:48 s:3.3.6] `lswi` loads n bytes from EA = (RA|0) into the low-order words of RT onward, left to right, with GPR 0 after GPR 31, and sets the high-order word and the unfilled bytes to 0.
#[test]
fn a_string_load_of_part_of_a_word_puts_its_bytes_at_the_left_of_the_low_word() {
    let between = [std(0, 1, 0), lswi(0, 1, 2)];
    assert_eq!(
        after_a_load_of_part_of_a_copy(0, 0x8000, &between),
        [(4, Some(75)), (QUIET_SC, Some(77))]
    );
    assert_eq!(
        after_a_load_of_part_of_a_copy(0x8000, 0x8000, &between),
        [(0x8004, Some(75)), (QUIET_SC, Some(77))]
    );
    let after_a_word = [std(0, 1, 0), lswi(31, 1, 6)];
    assert_eq!(
        after_a_load_of_part_of_a_copy(0, 0x8000, &after_a_word),
        [(4, None), (QUIET_SC, Some(77))]
    );
    assert_eq!(
        after_a_load_of_part_of_a_copy(0x8000, 0x8000, &after_a_word),
        [(0x8004, Some(75)), (QUIET_SC, Some(77))]
    );
}
