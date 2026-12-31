use super::*;

use cellgov_boot::MessagePart::{GuestBytes, Text};

#[test]
fn an_invariant_break_keeps_its_site_and_marks_its_detail() {
    let bytes = |count, shown| GuestBytes { count, shown };
    let rows = [
        (
            "a site and its detail",
            "lv2 host invariant break at a.site: path /a: b (the first of 1)",
            vec![
                Text("lv2 host invariant break at a.site: "),
                bytes(27, "path /a: b (the first of 1)"),
            ],
        ),
        ("no site", "no site", vec![bytes(7, "no site")]),
    ];
    for (row, line, parts) in rows {
        let marked = with_detail_marked(line);
        assert_eq!(cellgov_boot::message_parts(&marked), parts, "{row}");
    }
}
