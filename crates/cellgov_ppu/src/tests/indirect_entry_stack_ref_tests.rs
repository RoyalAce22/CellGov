use super::*;

/// A state with r11 at r1 plus 0 and no other address, which no join
/// marked as reached.
fn holding_r11() -> StackRefs {
    let mut state = StackRefs::default();
    state.step(&PpuInstruction::Addi {
        rt: 11,
        ra: 1,
        imm: 0,
    });
    state
}

/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
#[test]
fn a_path_that_no_join_marked_reached_joins_as_a_path_that_holds_no_address() {
    // A path not marked as reached contributes no address. If only the other path gives a GPR an address, the join also marks it as possibly holding another value.
    // The first path initializes an empty state with its own values.
    let mut joined = StackRefs::default();
    assert!(
        joined.join_path(&holding_r11()),
        "the first path changes it"
    );
    assert_eq!(joined.gpr(11), StackRef::at(0));
    assert_eq!(joined.gpr(11).exact(), Some(0));

    assert!(
        joined.join_path(&StackRefs::default()),
        "a path with no address changes it"
    );
    assert_eq!(
        joined.gpr(11),
        StackRef {
            offset: Some(0),
            unplaced: false,
            other: true,
        }
    );
    assert_eq!(joined.gpr(11).exact(), None);
}

/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
/// [CBE-Handbook p:738 s:A.2.3.2] The optional Book III words that the PPE implements are `tlbie`, `tlbiel`, `tlbsync` and `mtmsr`.
/// [CBE-Handbook p:739 s:A.2.4.1] An attempt to execute `popcntb` causes an illegal instruction exception.
/// [PPC-Book3 p:92 s:8.4] `lq` (primary opcode 56) is an optional word that loads the quadword at EA into RT and RT+1.
#[test]
fn a_word_that_moves_or_can_write_r1_changes_the_offset_of_another_copy_of_r1() {
    // r11 holds the old r1. After a `popcntb` or an `lq` into r1, the flow
    // cannot tell where r11 lies from the new r1.
    let r1_plus_16 = PpuInstruction::Addi {
        rt: 1,
        ra: 1,
        imm: 16,
    };
    let lq_0_r4 = |rt: u32| PpuInstruction::PpePrivileged {
        raw: 56 << 26 | rt << 21 | 4 << 16,
    };
    let rows = [
        (r1_plus_16, StackRef::at(-16)),
        (
            PpuInstruction::Popcntb { ra: 1, rs: 4 },
            StackRef::unplaced(),
        ),
        (PpuInstruction::Popcntb { ra: 4, rs: 1 }, StackRef::at(0)),
        (lq_0_r4(0), StackRef::unplaced()),
        (lq_0_r4(1), StackRef::unplaced()),
        (lq_0_r4(2), StackRef::at(0)),
    ];
    for (instruction, r11) in rows {
        let mut state = holding_r11();
        state.step(&instruction);
        assert_eq!(state.gpr(11), r11, "{instruction:?}");
    }
}
