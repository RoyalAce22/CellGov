use cellgov_ps3_abi::lv1::repository::{field, first_field, RepositoryKey};

use super::*;

fn read_row(values: Option<(u64, u64)>) -> RepositoryReadRow {
    let key = RepositoryKey {
        lpar: 2,
        n1: first_field(b"bi", 0),
        n2: field(b"pu", 0),
        n3: 0,
        n4: 0,
    };
    RepositoryReadRow {
        pup_sha256: "01".repeat(32),
        key,
        node: key.path(),
        first: 0,
        values,
    }
}

#[test]
fn a_read_row_whose_state_disagrees_with_its_values_is_refused() {
    let answered = repository_read_tsv(&[read_row(Some((1, 0)))]).unwrap();
    let refused = repository_read_tsv(&[read_row(None)]).unwrap();
    let one_value = answered.replace("\t0x0000000000000000\n", "\tnone\n");
    // (case, text, the state cell)
    let cases = [
        (
            "refused with values",
            answered.replace("\tanswered\t", "\trefused\t"),
            "refused",
        ),
        (
            "refused with one value",
            refused.replace("\tnone\n", "\t0x0000000000000000\n"),
            "refused",
        ),
        (
            "answered with no values",
            refused.replace("\trefused\t", "\tanswered\t"),
            "answered",
        ),
        ("answered with one value", one_value, "answered"),
    ];
    assert_eq!(cases.len(), 4);
    for (case, text, state) in cases {
        let table = archive::parse(&REPOSITORY_READ, &text).unwrap();
        assert_eq!(
            repository_read_rows(&table),
            Err(ArchiveError::BadCell {
                table: "repository_read",
                line: 2,
                column: "state",
                cell: state.to_string(),
                expected: REPOSITORY_READ.columns[8].kind.describe(),
            }),
            "{case}"
        );
    }
}
