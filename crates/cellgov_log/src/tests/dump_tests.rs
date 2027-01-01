use super::*;

#[test]
fn a_message_names_the_file_of_each_dump_and_reads_as_if_it_had_no_marks() {
    let bytes = memory_dump(4, "60 00 00 00");
    let marked = format!("mem[0x10]: {bytes}  {bytes}");
    let nested = memory_dump(2, &memory_dump(1, "a"));
    // The name, the message, what a reader sees, and the message without its
    // dumps.
    let rows: [(&str, &str, &str, Option<&str>); 10] = [
        ("no text", "", "", None),
        ("no mark", "steps: 5", "steps: 5", None),
        (
            "two dumps",
            &marked,
            "mem[0x10]: 60 00 00 00  60 00 00 00",
            Some("mem[0x10]: <4 bytes in memory.log>  <4 bytes in memory.log>"),
        ),
        (
            "a dump alone",
            &bytes,
            "60 00 00 00",
            Some("<4 bytes in memory.log>"),
        ),
        (
            "a dump in a dump",
            &nested,
            "1a",
            Some("<2 bytes in memory.log>"),
        ),
        (
            "no end",
            "a\u{fdd0}8\u{fdd1}00 11",
            "a00 11",
            Some("a<8 bytes in memory.log>"),
        ),
        ("an end with no start", "a\u{fdd2}b", "ab", None),
        ("an end before a number", "a\u{fdd2}5\u{fdd1}b", "a5b", None),
        ("a start with no number", "a\u{fdd0}b\u{fdd1}c", "abc", None),
        (
            "a start before a whole dump",
            "\u{fdd0}1\u{fdd1}a\u{fdd0}4\u{fdd1}00\u{fdd2}b",
            "a400b",
            Some("<1 bytes in memory.log>b"),
        ),
    ];
    for (row, message, read, without) in rows {
        assert_eq!(without_marks(message), read, "{row}");
        assert_eq!(without_dumps(message).as_deref(), without, "{row}");
    }
}
