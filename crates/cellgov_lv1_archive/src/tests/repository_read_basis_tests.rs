use cellgov_archive::parse;
use cellgov_ps3_abi::lv1::repository::{field, first_field, RepositoryKey};

use super::*;
use crate::REPOSITORY_READ_BASES;

/// A first read of `bi.pu` with `basis`, from a site in the kernel's
/// address range, so `pc` and `lr` have bit 63 set and differ, with a
/// device mask that differs from both.
fn read_row(basis: ReadBasis) -> RepositoryReadRow {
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
        pc: 0x8000_0000_0000_ce3c,
        lr: 0x8000_0000_0000_c85c,
        registered: 0x1f,
        basis,
        values: basis.answered().then_some((1, 0)),
    }
}

#[test]
fn every_basis_has_its_spec_label_and_round_trips_through_the_read_log() {
    let labels: Vec<&str> = BASES.iter().map(|basis| basis_label(*basis)).collect();
    assert_eq!(labels, REPOSITORY_READ_BASES);
    for basis in BASES {
        let row = read_row(basis);
        let text = repository_read_tsv(std::slice::from_ref(&row)).unwrap();
        let table = parse(&REPOSITORY_READ, &text).unwrap();
        assert_eq!(
            repository_read_rows(&table),
            Ok(vec![row]),
            "{}",
            basis_label(basis)
        );
    }
}
