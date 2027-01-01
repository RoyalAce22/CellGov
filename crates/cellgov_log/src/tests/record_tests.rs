use crate::guest_bytes;

use super::*;

#[test]
fn a_record_has_a_time_a_level_and_a_source_and_marks_its_further_lines() {
    let micros = Duration::from_micros;
    let rows = [
        // Each level, and the source of a message that names none.
        (
            micros(12_004_410),
            Level::Fatal,
            "outcome: FAULT at step 6\n  registers:\n\n    r0 =0x1",
            "   12.004410 FATAL outcome: FAULT at step 6\n             |   registers:\n\
             \x20            |\n             |     r0 =0x1\n",
        ),
        (
            micros(1),
            Level::Fatal,
            "no such title",
            "    0.000001 FATAL boot: no such title\n",
        ),
        (
            micros(0),
            Level::Error,
            "failed to write a: b",
            "    0.000000 ERROR boot: failed to write a: b\n",
        ),
        (
            micros(412_907),
            Level::Warn,
            "boot log: gone",
            "    0.412907 WARN  boot log: gone\n",
        ),
        (
            micros(312),
            Level::Info,
            "elf: a.elf",
            "    0.000312 INFO  elf: a.elf\n",
        ),
        (
            micros(1),
            Level::Info,
            "RUN_IDENTITY {\"a\": 1}",
            "    0.000001 INFO  boot: RUN_IDENTITY {\"a\": 1}\n",
        ),
        (
            micros(1),
            Level::Info,
            "profile:",
            "    0.000001 INFO  profile:\n",
        ),
        (
            micros(1),
            Level::Info,
            "at 12:30",
            "    0.000001 INFO  boot: at 12:30\n",
        ),
        (
            micros(1),
            Level::Info,
            "a_b-c.d: e",
            "    0.000001 INFO  a_b-c.d: e\n",
        ),
        (
            micros(1),
            Level::Warn,
            "no such region: a",
            "    0.000001 WARN  boot: no such region: a\n",
        ),
        (
            micros(1),
            Level::Debug,
            "mem[0x10] (main): 00",
            "    0.000001 DEBUG debug: mem[0x10] (main): 00\n",
        ),
        (
            micros(1),
            Level::Trace,
            "  -> hypercall 3",
            "    0.000001 TRACE trace:   -> hypercall 3\n",
        ),
        // No text, and no text in the first line.
        (micros(1), Level::Info, "", "    0.000001 INFO \n"),
        (
            micros(1),
            Level::Info,
            "\na",
            "    0.000001 INFO  boot:\n             | a\n",
        ),
        // Characters that a terminal or a reader acts on.
        (
            micros(1),
            Level::Info,
            "a: \x1b[2J\r\n\tb\0\u{7f}\u{85}\u{2028}\\n",
            "    0.000001 INFO  a: \\x1b[2J\\r\n\
             \x20            | \\tb\\x00\\x7f\\u{85}\\u{2028}\\n\n",
        ),
        // A line that looks like a record is not one.
        (
            micros(1),
            Level::Info,
            "a: b\n    0.000002 ERROR outcome: FAULT",
            "    0.000001 INFO  a: b\n             |     0.000002 ERROR outcome: FAULT\n",
        ),
        // Guest bytes, plain text with the form of their mark, and guest
        // bytes with a `>`.
        (
            micros(1),
            Level::Error,
            &format!(
                "a: <bytes 4: b> {}\n  {}",
                guest_bytes(4, "0x60000000"),
                guest_bytes(3, "<b>\n")
            ),
            "    0.000001 ERROR a: \\x3cbytes 4: b> <bytes 4: 0x60000000>\n\
             \x20            |   <bytes 3: <b\\x3e\\n>\n",
        ),
        // Runs longer than 9999 s, and longer than the column.
        (
            Duration::new(10_000, 999_999_999),
            Level::Info,
            "a: b",
            "10000.999999 INFO  a: b\n",
        ),
        (
            Duration::from_secs(123_456),
            Level::Warn,
            "a: b",
            "123456.000000 WARN  a: b\n",
        ),
    ];
    for (at, level, text, expected) in rows {
        assert_eq!(record(at, level, text), expected);
    }
}

#[test]
fn a_line_of_the_head_keeps_no_line_end() {
    assert_eq!(one_line("command: a\nb\tc"), "command: a\\nb\\tc");
}
