use cellgov_ps3_abi::lv1::repository::{field, first_field, AbsentNode, RepositoryKey, BUS_WALK};

use super::*;

fn pup(n: u8) -> String {
    format!("{n:02x}").repeat(32)
}

fn pup_row(n: u8, fw: &str) -> PupRow {
    PupRow {
        pup_sha256: pup(n),
        fw: fw.to_string(),
        size_bytes: 1,
        image_version: "0x0000000000000000".to_string(),
        source_note: "test".to_string(),
        acquired: None,
    }
}

fn region_2() -> RepositoryKey {
    RepositoryKey {
        lpar: 1,
        n1: first_field(b"bus", 1),
        n2: field(b"dev", 1),
        n3: field(b"reg", 2),
        n4: field(b"type", 0),
    }
}

fn absent_at(firmware: &'static [&'static str]) -> AbsentNode {
    AbsentNode {
        key: region_2(),
        firmware,
        walk: BUS_WALK,
    }
}

fn read_row(n: u8, answered: bool) -> RepositoryReadRow {
    RepositoryReadRow {
        pup_sha256: pup(n),
        key: region_2(),
        node: region_2().path(),
        first: 0,
        pc: 0x40,
        lr: 0,
        registered: 0,
        basis: if answered {
            ReadBasis::Absent
        } else {
            ReadBasis::Unsourced
        },
        values: answered.then_some((0, 0)),
    }
}

#[test]
fn an_answered_read_of_an_absent_key_needs_no_node_row() {
    let rows = repository_rows(
        &[],
        &[absent_at(&["4.93"])],
        &[read_row(1, true)],
        &[pup_row(1, "4.93")],
    );
    assert_eq!(rows, Ok(Vec::new()));
}

#[test]
fn a_read_of_a_key_absent_at_4_93_is_a_stale_read_unless_answered_at_4_93() {
    // (case, answered, firmware of the reading boot)
    let stale_reads: &[(&str, bool, &str)] = &[
        ("an answered read at another firmware", true, "3.70"),
        ("a refused read at the absent firmware", false, "4.93"),
    ];
    for &(case, answered, fw) in stale_reads {
        assert_eq!(
            repository_rows(
                &[],
                &[absent_at(&["4.93"])],
                &[read_row(1, answered)],
                &[pup_row(1, fw)],
            ),
            Err(RepositoryTableError::StaleRead {
                pup_sha256: pup(1),
                key: region_2(),
                answered,
            }),
            "{case}: answered {answered}, fw {fw}"
        );
    }
}

#[test]
fn an_absent_key_needs_a_read_only_at_a_logged_firmware() {
    let other = RepositoryKey {
        lpar: 2,
        n1: first_field(b"bi", 0),
        n2: field(b"pun", 0),
        n3: 0,
        n4: 0,
    };
    let other_read = RepositoryReadRow {
        key: other,
        node: other.path(),
        ..read_row(1, false)
    };
    let unread = Err(RepositoryTableError::UnreadAbsentKey {
        key: region_2(),
        fw: "4.93".to_string(),
    });
    // (case, reads, result)
    let cases: [(&str, Vec<RepositoryReadRow>, _); 2] = [
        (
            "a 4.93 boot that reads another key",
            vec![other_read],
            unread,
        ),
        ("no 4.93 boot logged", Vec::new(), Ok(Vec::new())),
    ];
    for (case, reads, result) in cases {
        assert_eq!(
            repository_rows(&[], &[absent_at(&["4.93"])], &reads, &[pup_row(1, "4.93")]),
            result,
            "{case}"
        );
    }
}
