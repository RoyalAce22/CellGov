use cellgov_archive::parse;
use cellgov_ps3_abi::lv1::repository::{
    field, first_field, NodeSource, ReadSite, RepositoryKey, RepositoryNode, SecondValue,
};

use super::*;

const PUP: &str = "0101010101010101010101010101010101010101010101010101010101010101";

fn rgntotal() -> RepositoryKey {
    RepositoryKey {
        lpar: 2,
        n1: first_field(b"bi", 0),
        n2: field(b"rgntotal", 0),
        n3: 0,
        n4: 0,
    }
}

fn captured_node() -> RepositoryNode {
    RepositoryNode {
        key: rgntotal(),
        v1: 0x0f9a_0000,
        v2: SecondValue::Unobserved {
            discarded_by: &[ReadSite {
                firmware: "4.93",
                sc: 0x40,
                lr: 0x44,
            }],
        },
        firmware: &["4.93"],
        source: NodeSource::ConsoleCapture {
            capture: "x",
            address: 0x80,
        },
    }
}

fn pup_row() -> PupRow {
    PupRow {
        pup_sha256: PUP.to_string(),
        fw: "4.93".to_string(),
        size_bytes: 1,
        image_version: "0x0000000000000000".to_string(),
        source_note: "test".to_string(),
        acquired: None,
    }
}

fn read_row() -> RepositoryReadRow {
    RepositoryReadRow {
        pup_sha256: PUP.to_string(),
        key: rgntotal(),
        node: rgntotal().path(),
        first: 0,
        pc: 0x40,
        lr: 0x44,
        registered: 0,
        basis: ReadBasis::Site,
        values: Some((0x0f9a_0000, 0)),
    }
}

#[test]
fn an_unobserved_second_value_renders_as_the_unobserved_label_and_never_as_0() {
    let rows = repository_rows(&[captured_node()], &[], &[read_row()], &[pup_row()]).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].v2, None);
    let text = repository_tsv(&rows).unwrap();
    let parsed = parse(&REPOSITORY, &text).unwrap();
    assert_eq!(parsed.rows.len(), 1);
    let v2 = REPOSITORY
        .columns
        .iter()
        .position(|c| c.name == "v2")
        .expect("a v2 column");
    assert_eq!(parsed.rows[0][v2], REPOSITORY_UNOBSERVED);
    assert_ne!(parsed.rows[0][v2], hex(0));
}

#[test]
fn the_v2_column_refuses_a_label_other_than_unobserved() {
    let rows = repository_rows(&[captured_node()], &[], &[read_row()], &[pup_row()]).unwrap();
    let text = repository_tsv(&rows).unwrap();
    let other = text.replace(REPOSITORY_UNOBSERVED, "unknown");
    assert!(matches!(
        parse(&REPOSITORY, &other),
        Err(ArchiveError::BadCell { column: "v2", .. })
    ));
}

/// The read of [`read_row`] logged with `basis` and `values` from the
/// site at `lr`.
fn logged(basis: ReadBasis, values: Option<(u64, u64)>, lr: u64) -> RepositoryReadRow {
    RepositoryReadRow {
        basis,
        values,
        lr,
        ..read_row()
    }
}

#[test]
fn the_gate_tells_a_site_refusal_from_a_stale_log_by_the_logged_site_and_basis() {
    let key = rgntotal();
    let pup = || PUP.to_string();
    let cases = [
        (
            "answered as a source-given node",
            logged(ReadBasis::Node, Some((0x0f9a_0000, 0)), 0x44),
            Err(RepositoryTableError::ChangedBasis {
                pup_sha256: pup(),
                key,
                logged: ReadBasis::Node,
                now: ReadBasis::Site,
            }),
        ),
        (
            "answered at a site the node no longer lists",
            logged(ReadBasis::Site, Some((0x0f9a_0000, 0)), 0x48),
            Err(RepositoryTableError::ChangedBasis {
                pup_sha256: pup(),
                key,
                logged: ReadBasis::Site,
                now: ReadBasis::UnlistedSite,
            }),
        ),
        (
            "refused as unsourced at an unlisted site",
            logged(ReadBasis::Unsourced, None, 0x48),
            Err(RepositoryTableError::ChangedBasis {
                pup_sha256: pup(),
                key,
                logged: ReadBasis::Unsourced,
                now: ReadBasis::UnlistedSite,
            }),
        ),
        (
            "refused at a site the node now lists",
            logged(ReadBasis::UnlistedSite, None, 0x44),
            Err(RepositoryTableError::StaleRead {
                pup_sha256: pup(),
                key,
                answered: false,
            }),
        ),
        (
            "refused at an unlisted site",
            logged(ReadBasis::UnlistedSite, None, 0x48),
            Err(RepositoryTableError::RefusedAtUnlistedSite {
                pup_sha256: pup(),
                key,
                pc: 0x40,
                lr: 0x48,
            }),
        ),
        (
            "return refused at a listed site",
            logged(ReadBasis::ReturnRefused, None, 0x44),
            Ok(()),
        ),
        (
            "return refused at an unlisted site",
            logged(ReadBasis::ReturnRefused, None, 0x48),
            Err(RepositoryTableError::ChangedBasis {
                pup_sha256: pup(),
                key,
                logged: ReadBasis::ReturnRefused,
                now: ReadBasis::UnlistedSite,
            }),
        ),
    ];
    assert_eq!(cases.len(), 7);
    for (case, read, expected) in cases {
        assert_eq!(
            repository_rows(&[captured_node()], &[], &[read], &[pup_row()]).map(|_| ()),
            expected,
            "{case}"
        );
    }
}

fn boot_read(values: Option<(u64, u64)>) -> cellgov_lv1::RepositoryRead {
    cellgov_lv1::RepositoryRead {
        key: rgntotal(),
        values,
        basis: if values.is_some() {
            ReadBasis::Site
        } else {
            ReadBasis::UnlistedSite
        },
        unit: cellgov_event::UnitId::new(1),
        pc: 0x40,
        lr: 0x44,
        registered: 0,
    }
}

#[test]
fn two_reads_of_one_key_that_disagree_are_refused_and_never_logged() {
    let answer = Some((0x0f9a_0000, 0));
    let cases = [
        (
            "answered, then answered with other values",
            [boot_read(answer), boot_read(Some((0x0f9a_0000, 1)))],
            MixedRepositoryRead::ChangedAnswer {
                key: rgntotal(),
                first_at: 0,
                later_at: 1,
                first: (0x0f9a_0000, 0),
                later: (0x0f9a_0000, 1),
            },
        ),
        (
            "answered, then refused",
            [boot_read(answer), boot_read(None)],
            MixedRepositoryRead::AnsweredAndRefused {
                key: rgntotal(),
                answered_at: 0,
                refused_at: 1,
            },
        ),
        (
            "refused, then answered",
            [boot_read(None), boot_read(answer)],
            MixedRepositoryRead::AnsweredAndRefused {
                key: rgntotal(),
                answered_at: 1,
                refused_at: 0,
            },
        ),
    ];
    assert_eq!(cases.len(), 3);
    for (case, reads, expected) in cases {
        assert_eq!(
            repository_read_rows_of(PUP, &reads),
            Err(expected),
            "{case}"
        );
    }
}
