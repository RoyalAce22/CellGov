//! Condition-register move and bit-logic instruction execution.

use super::*;

fn fresh() -> PpuState {
    PpuState::new()
}

fn run(insn: PpuInstruction, state: &mut PpuState) {
    let v = execute(&insn, state);
    assert!(matches!(v, ExecuteVerdict::Continue));
}

#[test]
fn mcrf_copies_cr_field() {
    let mut s = fresh();
    s.set_cr_field(2, 0b1011);
    run(PpuInstruction::Mcrf { crfd: 5, crfs: 2 }, &mut s);
    assert_eq!(s.cr_field(5), 0b1011);
    assert_eq!(s.cr_field(2), 0b1011);
}

type CrLogicalCtor = fn(u8, u8, u8) -> PpuInstruction;
type TruthFn = fn(bool, bool) -> bool;

#[test]
fn cr_logical_ops_match_their_truth_tables() {
    // [PPC-Book1 p:28 s:2.4.3] crand, cror, crxor and crnand set CR bit BT to
    // the and, or, xor and nand of CR bits BA and BB, and alter no other CR bit.
    // [PPC-Book1 p:29 s:2.4.3] crnor and creqv set CR bit BT to the nor and the
    // equivalence of BA and BB, and alter no other CR bit.
    // [PPC-Book1 p:29 s:2.4.3] crandc sets CR bit BT to BA and the complement of
    // BB, crorc to BA or the complement of BB, and neither alters another CR bit.
    let ops: [(&str, CrLogicalCtor, TruthFn); 8] = [
        (
            "crand",
            |bt, ba, bb| PpuInstruction::Crand { bt, ba, bb },
            |a, b| a & b,
        ),
        (
            "cror",
            |bt, ba, bb| PpuInstruction::Cror { bt, ba, bb },
            |a, b| a | b,
        ),
        (
            "crxor",
            |bt, ba, bb| PpuInstruction::Crxor { bt, ba, bb },
            |a, b| a ^ b,
        ),
        (
            "crnand",
            |bt, ba, bb| PpuInstruction::Crnand { bt, ba, bb },
            |a, b| !(a & b),
        ),
        (
            "crnor",
            |bt, ba, bb| PpuInstruction::Crnor { bt, ba, bb },
            |a, b| !(a | b),
        ),
        (
            "creqv",
            |bt, ba, bb| PpuInstruction::Creqv { bt, ba, bb },
            |a, b| !(a ^ b),
        ),
        (
            "crandc",
            |bt, ba, bb| PpuInstruction::Crandc { bt, ba, bb },
            |a, b| a & !b,
        ),
        (
            "crorc",
            |bt, ba, bb| PpuInstruction::Crorc { bt, ba, bb },
            |a, b| a | !b,
        ),
    ];
    let inputs = [(false, false), (false, true), (true, false), (true, true)];
    let (bt, ba, bb) = (5u8, 10u8, 11u8);
    let bt_mask = 1u32 << (31 - bt);
    let mut cases = 0;
    for (name, ctor, truth) in ops {
        for (a, b) in inputs {
            let expected = truth(a, b);
            let mut s = fresh();
            s.set_cr(0xA5A5_A5A5);
            s.set_cr_bit(ba, a);
            s.set_cr_bit(bb, b);
            s.set_cr_bit(bt, !expected);
            let before = s.cr();
            run(ctor(bt, ba, bb), &mut s);
            assert_eq!(s.cr_bit(bt), expected, "{name} a={a} b={b}: CR bit BT");
            assert_eq!(
                s.cr() & !bt_mask,
                before & !bt_mask,
                "{name} a={a} b={b}: CR bits other than BT"
            );
            cases += 1;
        }
    }
    assert_eq!(cases, 32);
}

#[test]
fn crnor_self_alias_is_crnot() {
    // The PowerPC `crnot BT, BA` mnemonic decomposes into
    // `crnor BT, BA, BA`, inverting bit BA into BT.
    // [PPC-Book1 p:155 s:B.3] crnot bx,by == crnor bx,by,by.
    let mut s = fresh();
    s.set_cr_bit(29, true);
    run(
        PpuInstruction::Crnor {
            bt: 30,
            ba: 29,
            bb: 29,
        },
        &mut s,
    );
    assert!(!s.cr_bit(30));

    s.set_cr_bit(29, false);
    run(
        PpuInstruction::Crnor {
            bt: 30,
            ba: 29,
            bb: 29,
        },
        &mut s,
    );
    assert!(s.cr_bit(30));
}

#[test]
fn cr_logical_does_not_touch_pc_or_lr() {
    let mut s = fresh();
    s.pc = 0x1000;
    s.set_lr(0xDEADBEEF);
    run(
        PpuInstruction::Crand {
            bt: 0,
            ba: 1,
            bb: 2,
        },
        &mut s,
    );
    assert_eq!(s.pc, 0x1000);
    assert_eq!(s.lr(), 0xDEADBEEF);
}

#[test]
fn mcrf_does_not_touch_other_fields() {
    let mut s = fresh();
    s.set_cr_field(0, 0b0001);
    s.set_cr_field(1, 0b0010);
    s.set_cr_field(2, 0b0100);
    s.set_cr_field(3, 0b1000);
    run(PpuInstruction::Mcrf { crfd: 1, crfs: 3 }, &mut s);
    assert_eq!(s.cr_field(0), 0b0001);
    assert_eq!(s.cr_field(1), 0b1000);
    assert_eq!(s.cr_field(2), 0b0100);
    assert_eq!(s.cr_field(3), 0b1000);
}
