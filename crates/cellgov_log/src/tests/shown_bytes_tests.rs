use super::*;

use MessagePart::{GuestBytes, Text};

#[test]
fn a_message_gives_its_parts_and_reads_as_if_it_had_no_marks() {
    let word = guest_bytes(4, "0x60000000");
    let marked = format!("raw={word}  Ori");
    let nested = guest_bytes(2, &guest_bytes(1, "a"));
    let bytes = |count, shown| GuestBytes { count, shown };
    let rows: [(&str, &str, Vec<MessagePart<'_>>, &str); 10] = [
        ("no text", "", vec![], ""),
        ("no mark", "steps: 5", vec![Text("steps: 5")], "steps: 5"),
        (
            "one part",
            &marked,
            vec![Text("raw="), bytes(4, "0x60000000"), Text("  Ori")],
            "raw=0x60000000  Ori",
        ),
        (
            "a part alone",
            &word,
            vec![bytes(4, "0x60000000")],
            "0x60000000",
        ),
        ("a part in a part", &nested, vec![bytes(2, "1a")], "1a"),
        (
            "no end",
            "a\u{fdd0}8\u{fdd1}00 11",
            vec![Text("a"), bytes(8, "00 11")],
            "a00 11",
        ),
        (
            "an end with no start",
            "a\u{fdd2}b",
            vec![Text("a"), Text("b")],
            "ab",
        ),
        (
            "an end before a number",
            "a\u{fdd2}5\u{fdd1}b",
            vec![Text("a"), Text("5"), Text("b")],
            "a5b",
        ),
        (
            "a start with no number",
            "a\u{fdd0}b\u{fdd1}c",
            vec![Text("a"), Text("b"), Text("c")],
            "abc",
        ),
        (
            "a start before a whole part",
            "\u{fdd0}1\u{fdd1}a\u{fdd0}4\u{fdd1}00\u{fdd2}b",
            vec![bytes(1, "a\u{fdd0}4\u{fdd1}00"), Text("b")],
            "a400b",
        ),
    ];
    for (row, message, parts, read) in rows {
        assert_eq!(message_parts(message), parts, "{row}");
        assert_eq!(without_marks(message), read, "{row}");
    }
}
