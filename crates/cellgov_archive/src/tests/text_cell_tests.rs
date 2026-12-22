use super::*;
use crate::spec::OwnerClass;

static TEXT_T: TableSpec = TableSpec {
    name: "text",
    owner: OwnerClass::Curated,
    columns: &[Column::req("text", ColumnKind::Text)],
    key: &["text"],
    regenerate: None,
    gate: "g",
};

#[test]
fn a_text_cell_is_printable_ascii_with_no_space_at_either_end() {
    let good = "[OFW-4.93 lv1 a:0x307D2C] holds `net_control`, r3 = 0x1 (~ok).";
    assert_eq!(
        parse(&TEXT_T, &format!("text\n{good}\n")).map(|t| t.rows),
        Ok(vec![vec![good.to_string()]])
    );
    for bad in [" leading", "bell\u{7}", "delete\u{7f}", "trailing "] {
        assert_eq!(
            parse(&TEXT_T, &format!("text\n{bad}\n")),
            Err(ArchiveError::BadCell {
                table: "text",
                line: 2,
                column: "text",
                cell: bad.to_string(),
                expected: "printable ASCII text with no space at either end".to_string(),
            }),
            "cell {bad:?}"
        );
    }
    assert_eq!(
        parse(&TEXT_T, "text\nnon-ASCII \u{e9}\n"),
        Err(ArchiveError::NonAscii {
            table: "text",
            line: 2,
        })
    );
}
