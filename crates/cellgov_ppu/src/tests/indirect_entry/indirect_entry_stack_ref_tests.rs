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

mod stored_address {
    use super::*;

    /// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
    /// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
    /// [CBE-Handbook p:739 s:A.2.4.1] An attempt to execute `popcntb` causes an illegal instruction exception.
    /// [PPC-Book1 p:40 s:3.3.3] A store with update places EA into RA.
    #[test]
    fn a_load_after_a_possible_write_of_r1_and_a_store_gets_each_address_that_can_remain() {
        // r10 holds r1 plus 32 and r11 holds r1 plus 0. A `stdu` that opens a
        // frame of 32 bytes stores a back chain at 0, which holds r1 plus 32.
        let popcntb = PpuInstruction::Popcntb { ra: 1, rs: 4 };
        let std = |rs, imm| PpuInstruction::Std { rs, ra: 1, imm };
        let ld = |imm| PpuInstruction::Ld { rt: 12, ra: 1, imm };
        let stdu = PpuInstruction::Stdu {
            rs: 1,
            ra: 1,
            imm: -32,
        };
        let or_other = StackRef {
            offset: Some(0),
            unplaced: false,
            other: true,
        };
        let either = StackRef {
            offset: None,
            unplaced: true,
            other: false,
        };
        let rows = [
            (
                "a back chain into a doubleword that holds another address",
                vec![std(10, -32), popcntb, stdu, ld(0)],
                either,
            ),
            (
                "a back chain into a doubleword that holds no address",
                vec![popcntb, stdu, ld(0)],
                StackRef::at(32),
            ),
            (
                "a back chain into a doubleword that holds the same address",
                vec![std(11, -32), popcntb, stdu, ld(0)],
                StackRef::at(32),
            ),
            // The error handler of the `popcntb` can move r1. The second store
            // can then miss the doubleword that r31 reaches, which still holds
            // r1 plus 0.
            (
                "a load through an older copy of r1 after a store of another address",
                vec![
                    PpuInstruction::Mr { ra: 31, rs: 1 },
                    std(11, 16),
                    popcntb,
                    std(10, 16),
                    PpuInstruction::Ld {
                        rt: 12,
                        ra: 31,
                        imm: 16,
                    },
                ],
                either,
            ),
            (
                "an address 7 bytes above the held doubleword",
                vec![std(11, 16), popcntb, std(10, 23), ld(16)],
                or_other,
            ),
            (
                "an address 7 bytes below the held doubleword",
                vec![std(11, 16), popcntb, std(10, 9), ld(16)],
                or_other,
            ),
            (
                "an address 8 bytes above the held doubleword",
                vec![std(11, 16), popcntb, std(10, 24), ld(16)],
                StackRef::at(0),
            ),
            (
                "an address 8 bytes below the held doubleword",
                vec![std(11, 16), popcntb, std(10, 8), ld(16)],
                StackRef::at(0),
            ),
            (
                "an address into a doubleword that holds no address",
                vec![popcntb, std(11, 16), ld(16)],
                StackRef::at(0),
            ),
        ];
        for (name, words, expected) in rows {
            let mut state = holding_r11();
            state.step(&PpuInstruction::Addi {
                rt: 10,
                ra: 1,
                imm: 32,
            });
            for word in &words {
                state.step(word);
            }
            assert_eq!(state.gpr(12), expected, "{name}");
        }
    }

    /// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
    /// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
    /// [CBE-Handbook p:739 s:A.2.4.1] An attempt to execute `popcntb` causes an illegal instruction exception.
    #[test]
    fn a_state_past_its_slot_limit_after_a_possible_write_of_r1_places_no_stored_address() {
        // Each store fills one more doubleword. A store after the limit adds
        // no doubleword, and the load of any offset can get any address.
        let mut state = holding_r11();
        state.step(&PpuInstruction::Popcntb { ra: 1, rs: 4 });
        let mut store = |slot: usize| {
            let imm = i16::try_from(8 * slot).expect("the offset fits");
            state.step(&PpuInstruction::Std { rs: 11, ra: 1, imm });
            state.step(&PpuInstruction::Ld { rt: 12, ra: 1, imm });
            state.gpr(12)
        };
        for slot in 0..SLOT_LIMIT {
            assert_eq!(store(slot), StackRef::at(0), "doubleword {slot}");
        }
        let unplaced = StackRef {
            offset: None,
            unplaced: true,
            other: true,
        };
        assert_eq!(store(SLOT_LIMIT), unplaced, "the store past the limit");
        assert_eq!(store(0), unplaced, "a store after the limit");
        assert_eq!(state.slots, BTreeMap::new(), "a store after the limit");
    }
}

mod r1_write_predicate {
    use super::*;

    /// [PPC-Book3 p:92 s:8.4] `lq` (primary opcode 56) loads the quadword at EA into RT and RT+1.
    /// [PPC-Book1 p:59] For `divdu`, a divisor of 0 leaves the contents of RT undefined.
    #[test]
    fn a_word_can_write_r1_when_it_can_also_leave_r1_unchanged() {
        let lq_0_r4 = |rt: u32| PpuInstruction::PpePrivileged {
            raw: 56 << 26 | rt << 21 | 4 << 16,
        };
        let divdu = |rt| PpuInstruction::Divdu {
            rt,
            ra: 3,
            rb: 4,
            oe: false,
            rc: false,
        };
        let rows = [
            ("a divide into r1", divdu(1), true),
            ("a divide into r5", divdu(5), false),
            ("a move into r1", PpuInstruction::Mflr { rt: 1 }, false),
            ("a system call", PpuInstruction::Sc { lev: 1 }, false),
            ("an lq into r0 and r1", lq_0_r4(0), true),
            ("an lq into r1 and r2", lq_0_r4(1), true),
            ("an lq into r2 and r3", lq_0_r4(2), false),
        ];
        for (name, decoded, expected) in rows {
            assert_eq!(can_write_r1(&decoded), expected, "{name}");
        }
    }
}

/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
/// [CBE-Handbook p:739 s:A.2.4.1] An attempt to execute `popcntb` causes an illegal instruction exception.
/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
#[test]
fn only_a_sure_write_of_r1_moves_another_copy_of_r1_and_a_possible_write_makes_its_store_unsure() {
    // r11 holds the old r1. The error handler of the `popcntb` can leave r1
    // unchanged. Each row gives where a store through r11 reaches after the
    // words, and after a join with a path that runs none of them.
    let store = PpuInstruction::Std {
        rs: 10,
        ra: 11,
        imm: 0,
    };
    let place = |state: &StackRefs| state.placed(&store).map(|placed| placed.place);
    let at = |by, surely| Place::At { by, surely };
    let r1_plus_16 = PpuInstruction::Addi {
        rt: 1,
        ra: 1,
        imm: 16,
    };
    let load_of_r1 = PpuInstruction::Ld {
        rt: 1,
        ra: 4,
        imm: 0,
    };
    let popcntb_r1 = PpuInstruction::Popcntb { ra: 1, rs: 4 };
    let r11_from_r1 = PpuInstruction::Addi {
        rt: 11,
        ra: 1,
        imm: 0,
    };
    let rows = [
        (vec![r1_plus_16], at(-16, true), Place::Unplaced),
        (vec![load_of_r1], Place::Unplaced, Place::Unplaced),
        (vec![popcntb_r1], at(0, false), at(0, false)),
        (
            vec![popcntb_r1, load_of_r1, r11_from_r1],
            at(0, true),
            at(0, true),
        ),
    ];
    for (words, after, joined) in rows {
        let mut state = holding_r11();
        for word in &words {
            state.step(word);
        }
        assert_eq!(place(&state), Some(after), "{words:?}");

        let mut join = StackRefs::default();
        join.join_path(&holding_r11());
        let before = join.clone();
        let changed = join.join_path(&state);
        assert_eq!(changed, join != before, "{words:?} at a join");
        assert_eq!(place(&join), Some(joined), "{words:?} at a join");

        // The same two paths bring nothing new, so the join is at a fixed point.
        assert!(!join.join_path(&state), "{words:?} at a second join");
        assert!(!join.join_path(&holding_r11()), "{words:?} at a third join");
        assert_eq!(place(&join), Some(joined), "{words:?} after the joins");
    }
}
