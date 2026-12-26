use super::*;
use cellgov_archive::{parse, Column, ColumnKind, OwnerClass, TableSpec};

const fn spec(name: &'static str, columns: &'static [Column]) -> TableSpec {
    TableSpec {
        name,
        owner: OwnerClass::Curated,
        columns,
        key: &["number"],
        regenerate: None,
        gate: "g",
    }
}

static CALLS: TableSpec = spec(
    "calls",
    &[
        Column::req("number", ColumnKind::Integer),
        Column::opt("name", ColumnKind::Ident),
    ],
);

static SLOTS: TableSpec = TableSpec {
    key: &["ordinal"],
    ..spec("slots", &[Column::req("ordinal", ColumnKind::Integer)])
};

#[test]
fn the_archive_names_are_the_named_hypercalls_and_every_syscall_number() {
    let calls = parse(&CALLS, "number\tname\n0\tallocate_memory\n7\tnone\n").unwrap();
    let slots = parse(&SLOTS, "ordinal\n1\n368\n").unwrap();
    assert_eq!(
        ArchiveNames::from_tables(&calls, &slots),
        Ok(ArchiveNames {
            hypercalls: ["allocate_memory".to_string()].into(),
            syscalls: [1, 368].into(),
        })
    );
    assert_eq!(
        ArchiveNames::from_tables(&slots, &slots),
        Err(FactsError::Archive(ArchiveError::ReferenceTargetMissing {
            table: "tag",
            column: "tag",
            target_table: "slots",
            target_column: "name",
        }))
    );
}
