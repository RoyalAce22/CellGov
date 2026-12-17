use cellgov_event::UnitId;
use cellgov_lv1::RepositoryRead;
use cellgov_ps3_abi::lv1::repository::{
    field, first_field, NodeSource, RepositoryKey, RepositoryNode, SecondValue,
};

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

fn bi(second: &[u8], index: u64) -> RepositoryKey {
    RepositoryKey {
        lpar: 2,
        n1: first_field(b"bi", 0),
        n2: field(second, index),
        n3: 0,
        n4: 0,
    }
}

const DUMP: NodeSource = NodeSource::PsdevwikiDump {
    alias: "PS3DEVWIKI-REPO",
    section: "3.41_GameOS",
};

fn node(key: RepositoryKey, v1: u64) -> RepositoryNode {
    node_at(key, v1, &["1.50"])
}

fn node_at(key: RepositoryKey, v1: u64, firmware: &'static [&'static str]) -> RepositoryNode {
    RepositoryNode {
        key,
        v1,
        v2: SecondValue::Given(0),
        firmware,
        source: DUMP,
    }
}

fn read(key: RepositoryKey, values: Option<(u64, u64)>) -> RepositoryRead {
    RepositoryRead {
        key,
        values,
        basis: if values.is_some() {
            ReadBasis::Node
        } else {
            ReadBasis::Unsourced
        },
        unit: UnitId::new(1),
        pc: 0x40,
        lr: 0,
        registered: 0,
    }
}

fn read_row(n: u8, key: RepositoryKey, first: usize, answered: bool) -> RepositoryReadRow {
    RepositoryReadRow {
        pup_sha256: pup(n),
        key,
        node: key.path(),
        first,
        pc: 0x40,
        lr: 0,
        registered: 0,
        basis: if answered {
            ReadBasis::Node
        } else {
            ReadBasis::Unsourced
        },
        values: answered.then_some((1, 0)),
    }
}

#[test]
fn one_boot_gives_one_row_per_key_at_its_first_read() {
    // The second read of `pun` differs from the first in every field
    // but the key and the answer, so a row that took any of them from it
    // would show.
    let first_of_pun = RepositoryRead {
        lr: 0x44,
        registered: 0x1f,
        ..read(bi(b"pun", 0), Some((1, 0)))
    };
    let later_of_pun = RepositoryRead {
        basis: ReadBasis::Site,
        pc: 0x80,
        lr: 0x88,
        registered: 0x3f,
        ..read(bi(b"pun", 0), Some((1, 0)))
    };
    let reads = [
        first_of_pun,
        read(bi(b"pu", 0), Some((1, 0))),
        later_of_pun,
        read(bi(b"pu", 1), None),
    ];
    let rows = repository_read_rows_of(&pup(1), &reads).unwrap();
    assert_eq!(
        rows,
        vec![
            read_row(1, bi(b"pu", 0), 1, true),
            read_row(1, bi(b"pu", 1), 3, false),
            RepositoryReadRow {
                lr: 0x44,
                registered: 0x1f,
                ..read_row(1, bi(b"pun", 0), 0, true)
            },
        ]
    );
}

#[test]
fn a_node_row_lists_the_firmware_the_node_names() {
    let pups = [pup_row(1, "1.50"), pup_row(2, "4.93")];
    let reads = [
        read_row(2, bi(b"pun", 0), 0, true),
        read_row(1, bi(b"pun", 0), 0, true),
        read_row(1, bi(b"pu", 1), 1, false),
    ];
    // No read row names 3.70, so its boot logs no read.
    let rows = repository_rows(
        &[node_at(bi(b"pun", 0), 1, &["1.50", "3.70", "4.93"])],
        &[],
        &reads,
        &pups,
    )
    .unwrap();
    assert_eq!(
        rows,
        vec![RepositoryRow {
            key: bi(b"pun", 0),
            node: "bi.pun".to_string(),
            v1: 1,
            v2: Some(0),
            fw: vec!["1.50".to_string(), "3.70".to_string(), "4.93".to_string()],
            source: "psdevwiki",
            citation: "PS3DEVWIKI-REPO",
            section: Some("3.41_GameOS".to_string()),
        }]
    );
}

#[test]
fn two_nodes_of_one_key_give_two_rows_ascending_by_firmware() {
    let pups = [pup_row(1, "1.50"), pup_row(2, "4.93")];
    let reads = [
        read_row(1, bi(b"pun", 0), 0, true),
        RepositoryReadRow {
            values: Some((2, 0)),
            ..read_row(2, bi(b"pun", 0), 0, true)
        },
    ];
    let nodes = [
        node_at(bi(b"pun", 0), 2, &["4.93"]),
        node_at(bi(b"pun", 0), 1, &["1.50"]),
    ];
    let rows = repository_rows(&nodes, &[], &reads, &pups).unwrap();
    let cells: Vec<(u64, Vec<String>)> = rows.into_iter().map(|r| (r.v1, r.fw)).collect();
    assert_eq!(
        cells,
        vec![(1, vec!["1.50".to_string()]), (2, vec!["4.93".to_string()])]
    );
}

#[test]
fn a_node_no_boot_reads_is_refused() {
    let pups = [pup_row(1, "1.50")];
    let reads = [read_row(1, bi(b"pun", 0), 0, true)];
    let nodes = [node(bi(b"pun", 0), 1), node(bi(b"spun", 0), 6)];
    assert_eq!(
        repository_rows(&nodes, &[], &reads, &pups),
        Err(RepositoryTableError::UnreadNode {
            key: bi(b"spun", 0),
            fw: "1.50".to_string(),
        })
    );
}

#[test]
fn a_node_that_names_a_firmware_whose_boot_does_not_read_it_is_refused() {
    let pups = [pup_row(1, "1.50"), pup_row(2, "4.93")];
    let reads = [
        read_row(1, bi(b"pun", 0), 0, true),
        read_row(2, bi(b"pu", 0), 0, false),
    ];
    let nodes = [node_at(bi(b"pun", 0), 1, &["1.50", "4.93"])];
    assert_eq!(
        repository_rows(&nodes, &[], &reads, &pups),
        Err(RepositoryTableError::UnreadNode {
            key: bi(b"pun", 0),
            fw: "4.93".to_string(),
        })
    );
}

#[test]
fn a_read_answered_at_a_firmware_the_node_does_not_name_is_stale() {
    let pups = [pup_row(1, "1.50"), pup_row(2, "4.93")];
    let reads = [
        read_row(1, bi(b"pun", 0), 0, true),
        read_row(2, bi(b"pun", 0), 0, true),
    ];
    assert_eq!(
        repository_rows(&[node(bi(b"pun", 0), 1)], &[], &reads, &pups),
        Err(RepositoryTableError::StaleRead {
            pup_sha256: pup(2),
            key: bi(b"pun", 0),
            answered: true,
        })
    );
}

#[test]
fn a_logged_state_or_value_the_node_table_contradicts_is_stale() {
    let pups = [pup_row(1, "1.50")];
    let key = bi(b"pu", 0);
    let changed = |logged| RepositoryTableError::ChangedValue {
        pup_sha256: pup(1),
        key,
        logged,
        served: (1, 0),
    };
    let stale = |answered| RepositoryTableError::StaleRead {
        pup_sha256: pup(1),
        key,
        answered,
    };
    // (case, nodes, logged values, refusal)
    let cases = [
        ("answered with no row", vec![], Some((1, 0)), stale(true)),
        (
            "v1 changed",
            vec![node(key, 1)],
            Some((2, 0)),
            changed((2, 0)),
        ),
        (
            "v2 changed",
            vec![node(key, 1)],
            Some((1, 7)),
            changed((1, 7)),
        ),
        ("refused with a row", vec![node(key, 1)], None, stale(false)),
    ];
    assert_eq!(cases.len(), 4);
    for (case, nodes, values, refusal) in cases {
        let reads = [RepositoryReadRow {
            values,
            ..read_row(1, key, 0, values.is_some())
        }];
        assert_eq!(
            repository_rows(&nodes, &[], &reads, &pups),
            Err(refusal),
            "{case}"
        );
    }
}

#[test]
fn a_read_of_an_unknown_pup_is_refused() {
    let reads = [read_row(9, bi(b"pun", 0), 0, true)];
    assert_eq!(
        repository_rows(
            &[node(bi(b"pun", 0), 1)],
            &[],
            &reads,
            &[pup_row(1, "1.50")]
        ),
        Err(RepositoryTableError::UnknownPup { pup_sha256: pup(9) })
    );
}

#[test]
fn bi_pu_index_0_and_index_1_are_two_read_rows_that_round_trip() {
    let rows = vec![
        read_row(1, bi(b"pu", 1), 3, false),
        read_row(1, bi(b"pu", 0), 1, true),
    ];
    let text = repository_read_tsv(&rows).unwrap();
    let parsed = repository_read_rows(&archive::parse(&REPOSITORY_READ, &text).unwrap()).unwrap();
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0], rows[1]);
    assert_eq!(parsed[1], rows[0]);
    assert_eq!(parsed[0].node, "bi.pu");
    assert_eq!(parsed[1].node, "bi.pu+1");
}

#[test]
fn a_partition_id_with_bit_63_set_round_trips_through_both_tables() {
    let key = RepositoryKey {
        lpar: 0x8000_0000_0000_0001,
        ..bi(b"pun", 0)
    };
    let reads = vec![read_row(1, key, 0, true)];
    let text = repository_read_tsv(&reads).unwrap();
    let parsed = repository_read_rows(&archive::parse(&REPOSITORY_READ, &text).unwrap()).unwrap();
    assert_eq!(parsed, reads);

    let rows = repository_rows(&[node(key, 1)], &[], &reads, &[pup_row(1, "1.50")]).unwrap();
    let text = repository_tsv(&rows).unwrap();
    let table = archive::parse(&REPOSITORY, &text).unwrap();
    assert_eq!(table.rows.len(), 1);
    assert_eq!(table.rows[0][0], "0x8000000000000001");
}

#[test]
fn a_key_word_renders_as_16_hex_digits() {
    let rows = vec![read_row(1, bi(b"pu", 1), 0, false)];
    let text = repository_read_tsv(&rows).unwrap();
    let line = text.lines().last().unwrap();
    let cells: Vec<&str> = line.split('\t').collect();
    assert_eq!(
        &cells[1..6],
        &[
            "0x0000000000000002",
            "0x0000000062690000",
            "0x7075000000000001",
            "0x0000000000000000",
            "0x0000000000000000"
        ]
    );
}

#[test]
fn replacing_a_pups_reads_keeps_every_other_pup() {
    let mut rows = vec![
        read_row(1, bi(b"pun", 0), 0, true),
        read_row(2, bi(b"pun", 0), 0, true),
    ];
    replace_repository_reads(&mut rows, &pup(1), vec![read_row(1, bi(b"pu", 0), 0, true)]);
    assert_eq!(
        rows,
        vec![
            read_row(2, bi(b"pun", 0), 0, true),
            read_row(1, bi(b"pu", 0), 0, true),
        ]
    );
}
