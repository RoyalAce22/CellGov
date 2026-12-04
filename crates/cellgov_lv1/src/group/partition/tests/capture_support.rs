//! Readers of the lv1 repository node captures that the console
//! repository tests replay.

/// Parses a capture cell in `0x` hex form.
pub(super) fn hex(cell: &str) -> u64 {
    let digits = cell
        .strip_prefix("0x")
        .unwrap_or_else(|| panic!("{cell} is not 0x hex"));
    u64::from_str_radix(digits, 16).unwrap_or_else(|e| panic!("{cell}: {e}"))
}

/// The one data row of the `node.tsv` of `probe`, split into its cells, or
/// `None` when the probe has no capture under the reference profile.
pub(super) fn captured_node(probe: &str) -> Option<Vec<String>> {
    let path = cellgov_micro_suite::reference_peek!(probe, "node.tsv")?;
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
    Some(row)
}
