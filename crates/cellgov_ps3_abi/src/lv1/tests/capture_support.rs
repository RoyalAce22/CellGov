//! Readers of the peek captures that the lv1 tests check served values
//! against.

use crate::lv1::repository::{lookup, NodeSource, RepositoryKey, RepositoryNode, SecondValue};

/// Parses a capture cell in `0x` hex form.
pub(crate) fn hex(cell: &str) -> u64 {
    let digits = cell
        .strip_prefix("0x")
        .unwrap_or_else(|| panic!("{cell} is not 0x hex"));
    u64::from_str_radix(digits, 16).unwrap_or_else(|e| panic!("{cell}: {e}"))
}

/// The value of the field `field` in the file `file` of the peek capture
/// `capture`. Both reads of the word must agree.
pub(crate) fn peek_field(capture: &str, file: &str, field: &str) -> u64 {
    let path = cellgov_micro_suite::required_peek!(capture, file);
    let name = path.display().to_string();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("address\tfield\twidth\treads\tagree\tvalue"),
        "{name}: header"
    );
    let row: Vec<&str> = lines
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .find(|row| row.get(1) == Some(&field))
        .unwrap_or_else(|| panic!("{name}: no row for {field}"));
    assert_eq!(
        (row[2], row[3], row[4]),
        ("8", "2", "yes"),
        "{name}: {field}"
    );
    u64::from_str_radix(row[5].trim_start_matches("0x"), 16)
        .unwrap_or_else(|e| panic!("{name}: {field}: {e}"))
}

/// The one data row of the `node.tsv` of `capture`, split into its cells.
pub(crate) fn captured_node(capture: &str) -> Vec<String> {
    let path = cellgov_micro_suite::required_peek!(capture, "node.tsv");
    let name = path.display().to_string();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("fw\tlpar\tn1\tn2\tn3\tn4\taddress\treads\tagree\tv1\tv2"),
        "{name}: header"
    );
    let row: Vec<String> = lines
        .next()
        .unwrap_or_else(|| panic!("{name}: no data row"))
        .split('\t')
        .map(str::to_string)
        .collect();
    assert_eq!(lines.next(), None, "{name}: one data row");
    assert_eq!(row.len(), 11, "{name}: {row:?}");
    assert_eq!(
        (row[7].as_str(), row[8].as_str()),
        ("2", "yes"),
        "{name}: two reads that agree"
    );
    row
}

/// Asserts that the 4.93 node at `key` answers the values of the captured
/// `row` and cites `capture` at the captured address, and returns the node.
pub(crate) fn assert_node_answers_capture(
    row: &[String],
    key: &RepositoryKey,
    capture: &'static str,
) -> &'static RepositoryNode {
    let path = key.path();
    assert_eq!(row[0], "4.93", "{path}: the captured firmware");
    assert_eq!(
        row[1].parse::<u64>().expect("a decimal lpar"),
        key.lpar,
        "{path}: the captured lpar"
    );
    assert_eq!(
        [hex(&row[2]), hex(&row[3]), hex(&row[4]), hex(&row[5])],
        [key.n1, key.n2, key.n3, key.n4],
        "{path}: the captured key"
    );
    let node = lookup(key, &row[0]).unwrap_or_else(|| panic!("{path}: no 4.93 row"));
    assert_eq!(node.v1, hex(&row[9]), "{path}: v1");
    assert_eq!(node.v2, SecondValue::Given(hex(&row[10])), "{path}: v2");
    assert_eq!(
        node.source,
        NodeSource::Lv1NodeCapture {
            capture,
            address: hex(&row[6]),
        },
        "{path}: the source"
    );
    assert_eq!(node.source.class(), "console", "{path}: the source class");
    assert_eq!(node.source.citation(), capture, "{path}: the citation");
    assert_eq!(
        node.source.section().as_deref(),
        Some(row[6].as_str()),
        "{path}: the cited address"
    );
    node
}
