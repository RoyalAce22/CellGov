use super::*;

#[test]
fn only_identical_borrowed_specs_can_share_a_table() {
    let planned = plan(SOURCES, &[]).unwrap();
    let expected = LV2.own.len() + 1 + LV1.own.len() + FACTS.own.len();
    assert_eq!(planned.len(), expected);
    for key in crate::keys::KEY_COLUMNS {
        let table = planned
            .iter()
            .find(|table| table.spec.name == key.table)
            .unwrap();
        assert!(
            table
                .spec
                .columns
                .iter()
                .any(|column| column.name == key.column),
            "{key:?}"
        );
    }
    for name in ["firmware", "kernel", "pup"] {
        let owners: Vec<_> = planned
            .iter()
            .filter(|t| t.spec.name == name)
            .map(|t| t.source)
            .collect();
        assert_eq!(owners, ["lv2"]);
    }
    let duplicate = Source {
        name: "duplicate",
        own: LV1.borrowed,
        ..FACTS
    };
    const WRONG: &[TableSpec] = &[TableSpec {
        name: "firmware",
        ..CENSUS
    }];
    let different = Source {
        borrowed: WRONG,
        ..FACTS
    };
    let conflict_cases = [("duplicate", duplicate), ("facts", different)];
    for (expected_second, source) in conflict_cases {
        let result = plan(&[LV2, source], &[]);
        assert!(
            matches!(
                result,
                Err(RefDbError::TableConflict {
                    table: "firmware",
                    first: "lv2",
                    second,
                }) if second == expected_second
            ),
            "{expected_second}: {result:?}"
        );
    }
    assert!(matches!(
        plan(&[FACTS], &[]),
        Err(RefDbError::BorrowedTableMissing {
            table: "firmware",
            source_name: "facts"
        })
    ));
}
