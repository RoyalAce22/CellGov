use super::hypercall_constant_join_tests::{
    bctr, mtctr, sites, skip, twenty_pass_loop, EVERY_UNRESOLVED, WINDOW_RESOLVED,
};
use super::hypercall_ctr_decrement_tests::VECTOR;
use super::hypercall_entry_tests::word;
use super::*;
use crate::instruction::ops::VxOp;

use PpuInstruction as I;

/// The loop that marks r3 lost, then `tail`, then `mfcr r4; mtctr r4;
/// bctr`.
fn loop_then_bctr_of_cr(tail: &[u32]) -> Vec<u32> {
    let mut words = twenty_pass_loop();
    words.extend_from_slice(tail);
    words.extend([word(I::Mfcr { rt: 4 }), mtctr(4), bctr()]);
    words
}

/// The vector compare `op` of v0 with v2 into v1, with Rc = `rc`.
fn vcmp(op: VxOp, rc: bool) -> u32 {
    word(I::Vx {
        op,
        rc,
        vt: 1,
        va: 0,
        vb: 2,
    })
}

/// `vcmpequb. v1,v0,v2`.
fn vcmpequb_dot() -> u32 {
    vcmp(VxOp::Vcmpequb, true)
}

/// Each word that places bits of its EA into v0, with RA at `ra` and RB
/// at `rb`.
///
/// [AltiVec-PEM p:6-18 s:6.2] `lvsl` places a vector computed from sh = EA\[28:31\] into VD.
/// [AltiVec-PEM p:6-20 s:6.2] `lvsr` places a vector computed from sh = EA\[28:31\] into VD.
/// [AltiVec-PEM p:6-14 s:6.2] `lvebx` loads the byte at EA into byte EA\[28:31\] of VD.
/// [CBE-Handbook p:710 s:24.9] `lvlx` and `lvrx` load the left and right parts of a quadword at an unaligned EA.
fn address_words(ra: u8, rb: u8) -> [u32; 5] {
    [
        word(I::Lvsl { vt: 0, ra, rb }),
        word(I::Lvsr { vt: 0, ra, rb }),
        word(I::Lvebx { vt: 0, ra, rb }),
        word(I::Lvlx { vt: 0, ra, rb }),
        word(I::Lvrx { vt: 0, ra, rb }),
    ]
}

/// [AltiVec-PEM p:6-54 s:6.2] `vcmpequb.` sets CR\[24:27\] to t || 0b0 || f || 0b0 from the elements of VD.
/// [PPC-Book1 p:83 s:3.3.13] `mfcr` places CR into RT 32:63.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_cr6_from_a_vr_that_took_bits_of_a_lost_gpr_leaves_every_site_unresolved() {
    let lost = [address_words(0, 3), address_words(3, 5)].concat();
    assert_eq!(lost.len(), 10);
    for into_vr in lost {
        let words = loop_then_bctr_of_cr(&[into_vr, vcmpequb_dot()]);
        assert_eq!(sites(VECTOR, &words), EVERY_UNRESOLVED, "{into_vr:08x}");
    }
    let kept = [address_words(0, 5), address_words(5, 6)].concat();
    assert_eq!(kept.len(), 10);
    for into_vr in kept {
        let words = loop_then_bctr_of_cr(&[into_vr, vcmpequb_dot()]);
        assert_eq!(sites(VECTOR, &words), WINDOW_RESOLVED, "{into_vr:08x}");
    }
}

/// The mark of v0 reaches CR6 through each vector compare with Rc = 1,
/// and through no vector compare with Rc = 0.
///
/// [AltiVec-PEM p:2-7 s:2.4] A vector compare with Rc = 1 updates CR6.
/// [AltiVec-PEM p:6-18 s:6.2] `lvsl` places a vector computed from sh = EA\[28:31\] into VD.
#[test]
fn only_a_vector_compare_with_rc_set_moves_the_vr_mark_into_cr6() {
    let lvsl = word(I::Lvsl {
        vt: 0,
        ra: 0,
        rb: 3,
    });
    for op in [VxOp::Vcmpequb, VxOp::Vcmpgtsw, VxOp::Vcmpbfp] {
        let words = loop_then_bctr_of_cr(&[lvsl, vcmp(op, true)]);
        assert_eq!(
            sites(VECTOR, &words),
            EVERY_UNRESOLVED,
            "{op:?} with Rc = 1"
        );
        let words = loop_then_bctr_of_cr(&[lvsl, vcmp(op, false)]);
        assert_eq!(sites(VECTOR, &words), WINDOW_RESOLVED, "{op:?} with Rc = 0");
    }
}

/// A vector compare with Rc = 1 writes each bit of CR6, so it replaces
/// the mark that a compare of the lost r3 put into CR6. A later `lvsl`
/// from r5 writes one VR, so the VRs keep the mark of the `lvsl` from r3.
///
/// [AltiVec-PEM p:6-54 s:6.2] `vcmpequb.` sets CR\[24:27\] to t || 0b0 || f || 0b0 from the elements of VD.
/// [PPC-Book1 p:60 s:3.3.9] A compare sets the CR field BF from a comparison of RA with SI, UI or RB, and copies XER\[SO\] into bit 3 of the field.
#[test]
fn a_vector_compare_replaces_the_mark_of_cr6_and_a_vr_write_keeps_the_mark_of_the_vrs() {
    let cmpd_cr6_r3 = word(I::Cmpd {
        bf: 6,
        ra: 3,
        rb: 3,
    });
    let lvsl = |rb: u8| word(I::Lvsl { vt: 0, ra: 0, rb });
    let replaced = loop_then_bctr_of_cr(&[cmpd_cr6_r3, lvsl(5), vcmpequb_dot()]);
    assert_eq!(sites(VECTOR, &replaced), WINDOW_RESOLVED);
    let kept = loop_then_bctr_of_cr(&[lvsl(3), lvsl(5), vcmpequb_dot()]);
    assert_eq!(sites(VECTOR, &kept), EVERY_UNRESOLVED);
}

/// The `blt` skips the `lvsl` of the lost r3 on its taken path, and the
/// fall-through path brings the mark of the VRs to the join word. Then a
/// `b` skips the `lvsl` on the fall-through path, and the taken path of
/// the `blt` brings the mark.
///
/// [PPC-Book1 p:20 s:2.4.1] BO 011at branches if the CR bit is 1 and does not decrement CTR.
/// [PPC-Book1 p:24 s:2.4] `b` and `bc` reach CIA + EXTS(displacement), or EXTS(displacement) when AA = 1.
/// [AltiVec-PEM p:6-18 s:6.2] `lvsl` places a vector computed from sh = EA\[28:31\] into VD.
#[test]
fn a_join_word_takes_the_mark_of_the_vrs_from_the_path_that_brings_it() {
    let lvsl = word(I::Lvsl {
        vt: 0,
        ra: 0,
        rb: 3,
    });
    let words = loop_then_bctr_of_cr(&[skip(1), lvsl, vcmpequb_dot()]);
    assert_eq!(sites(VECTOR, &words), EVERY_UNRESOLVED);
    let over_lvsl = word(I::B {
        offset: 8,
        aa: false,
        link: false,
    });
    let words = loop_then_bctr_of_cr(&[skip(1), over_lvsl, lvsl, vcmpequb_dot()]);
    assert_eq!(sites(VECTOR, &words), EVERY_UNRESOLVED);
}
