use cellgov_archive::parse;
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
        pc: 0x40,
        lr: 0,
        registered: 0,
        basis: if values.is_some() {
            ReadBasis::Node
        } else {
            ReadBasis::Unsourced
        },
        values,
    }
}

#[test]
fn a_read_row_whose_state_or_basis_disagrees_with_its_values_is_refused() {
    let answered = repository_read_tsv(&[read_row(Some((1, 0)))]).unwrap();
    let refused = repository_read_tsv(&[read_row(None)]).unwrap();
    let one_value = answered.replace("\t0x0000000000000000\n", "\tnone\n");
    // (case, text, the bad column, its cell)
    let cases = [
        (
            "answered as unsourced",
            answered.replace("\tanswered\tnode\t", "\tanswered\tunsourced\t"),
            "basis",
            "unsourced",
        ),
        (
            "answered with no values",
            refused.replace("\trefused\t", "\tanswered\t"),
            "state",
            "answered",
        ),
        ("answered with one value", one_value, "state", "answered"),
        (
            "refused as a node",
            refused.replace("\trefused\tunsourced\t", "\trefused\tnode\t"),
            "basis",
            "node",
        ),
        (
            "refused with one value",
            refused.replace("\tnone\n", "\t0x0000000000000000\n"),
            "state",
            "refused",
        ),
        (
            "refused with values",
            answered.replace("\tanswered\t", "\trefused\t"),
            "state",
            "refused",
        ),
    ];
    assert_eq!(cases.len(), 6);
    for (case, text, column, cell) in cases {
        let table = parse(&REPOSITORY_READ, &text).unwrap();
        let kind = REPOSITORY_READ
            .columns
            .iter()
            .find(|c| c.name == column)
            .expect("a column of the table")
            .kind;
        assert_eq!(
            repository_read_rows(&table),
            Err(ArchiveError::BadCell {
                table: "repository_read",
                line: 2,
                column,
                cell: cell.to_string(),
                expected: kind.describe(),
            }),
            "{case}"
        );
    }
}
