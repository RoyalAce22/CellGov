use super::*;

#[test]
fn req_and_opt_set_only_the_nullable_flag() {
    let req = Column::req("a", ColumnKind::Integer);
    let opt = Column::opt("a", ColumnKind::Integer);
    assert_eq!(
        req,
        Column {
            name: "a",
            kind: ColumnKind::Integer,
            nullable: false,
            references: None,
        }
    );
    assert_eq!(
        opt,
        Column {
            nullable: true,
            ..req
        }
    );
}

#[test]
fn refs_sets_the_reference_and_keeps_the_other_fields() {
    let column = Column::opt("arm", ColumnKind::Ident).refs("arm", "arm");
    assert_eq!(
        column,
        Column {
            name: "arm",
            kind: ColumnKind::Ident,
            nullable: true,
            references: Some(("arm", "arm")),
        }
    );
}

#[test]
fn the_shared_foreign_keys_reference_their_target_tables() {
    assert_eq!(
        PUP_SHA256_FK,
        Column {
            name: "pup_sha256",
            kind: ColumnKind::Sha256,
            nullable: false,
            references: Some(("pup", "pup_sha256")),
        }
    );
    assert_eq!(
        ORDINAL_ROUTE_FK,
        Column {
            name: "ordinal",
            kind: ColumnKind::Integer,
            nullable: false,
            references: Some(("route", "ordinal")),
        }
    );
}
