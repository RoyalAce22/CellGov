use super::*;
use crate::spec::OwnerClass;

static KEYED: TableSpec = TableSpec {
    name: "keyed",
    owner: OwnerClass::Generated,
    columns: &[
        Column {
            name: "group",
            kind: ColumnKind::Ident,
            nullable: false,
            references: None,
        },
        Column {
            name: "note",
            kind: ColumnKind::Ident,
            nullable: false,
            references: None,
        },
        Column {
            name: "n",
            kind: ColumnKind::Integer,
            nullable: false,
            references: None,
        },
    ],
    key: &["group", "n"],
    regenerate: Some("r"),
    gate: "g",
};

fn row(cells: [&str; 3]) -> Vec<String> {
    cells.iter().map(|c| (*c).to_string()).collect()
}

#[test]
fn render_sorted_orders_rows_by_the_declared_key_with_integer_cells_numeric() {
    let rows = vec![
        row(["b", "x", "1"]),
        row(["a", "z", "10"]),
        row(["a", "y", "9"]),
        row(["B", "w", "2"]),
    ];
    let text = render_sorted(&KEYED, rows).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        text,
        "group\tnote\tn\nB\tw\t2\na\ty\t9\na\tz\t10\nb\tx\t1\n"
    );
}

#[test]
fn render_sorted_refuses_two_rows_with_one_key() {
    let rows = vec![row(["a", "x", "1"]), row(["a", "y", "1"])];
    assert_eq!(
        render_sorted(&KEYED, rows),
        Err(ArchiveError::DuplicateKey {
            table: "keyed",
            line: 3,
        })
    );
}
