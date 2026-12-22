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
