use super::*;

#[test]
fn a_record_has_a_step_a_level_and_a_source_and_marks_its_further_lines() {
    let rows = [
        // Each level, and the source of a message that names none.
        (
            Some(12_004_410),
            Level::Fatal,
            "outcome: FAULT at step 6\n  registers:\n\n    r0 =0x1",
            "    12004410 FATAL outcome: FAULT at step 6\n             |   registers:\n\
             \x20            |\n             |     r0 =0x1\n",
        ),
        (
            Some(1),
            Level::Fatal,
            "no such title",
            "           1 FATAL boot: no such title\n",
        ),
        (
            Some(0),
            Level::Error,
            "failed to write a: b",
            "           0 ERROR boot: failed to write a: b\n",
        ),
        (
            Some(1),
            Level::Warn,
            "boot log: gone",
            "           1 WARN  boot log: gone\n",
        ),
        (
            Some(1),
            Level::Info,
            "elf: a.elf",
            "           1 INFO  elf: a.elf\n",
        ),
        (
            Some(1),
            Level::Info,
            "RUN_IDENTITY {\"a\": 1}",
            "           1 INFO  boot: RUN_IDENTITY {\"a\": 1}\n",
        ),
        (
            Some(1),
            Level::Info,
            "profile:",
            "           1 INFO  profile:\n",
        ),
        (
            Some(1),
            Level::Info,
            "at 12:30",
            "           1 INFO  boot: at 12:30\n",
        ),
        (
            Some(1),
            Level::Info,
            "a_b-c.d: e",
            "           1 INFO  a_b-c.d: e\n",
        ),
        (
            Some(1),
            Level::Warn,
            "no such region: a",
            "           1 WARN  boot: no such region: a\n",
        ),
        (
            Some(1),
            Level::Debug,
            "mem[0x10] (main): 00",
            "           1 DEBUG debug: mem[0x10] (main): 00\n",
        ),
        (
            Some(1),
            Level::Trace,
            "  -> hypercall 3",
            "           1 TRACE trace:   -> hypercall 3\n",
        ),
        // No text, and no text in the first line.
        (Some(1), Level::Info, "", "           1 INFO \n"),
        (
            Some(1),
            Level::Info,
            "\na",
            "           1 INFO  boot:\n             | a\n",
        ),
        // Characters that a terminal or a reader acts on.
        (
            Some(1),
            Level::Info,
            "a: \x1b[2J\r\n\tb\0\u{7f}\u{85}\u{2028}\\n",
            "           1 INFO  a: \\x1b[2J\\r\n\
             \x20            | \\tb\\x00\\x7f\\u{85}\\u{2028}\\n\n",
        ),
        // A line that looks like a record is not one.
        (
            Some(1),
            Level::Info,
            "a: b\n           2 ERROR outcome: FAULT",
            "           1 INFO  a: b\n             |            2 ERROR outcome: FAULT\n",
        ),
        // A step that is longer than the column, and no step.
        (
            Some(1_234_567_890_123),
            Level::Warn,
            "a: b",
            "1234567890123 WARN  a: b\n",
        ),
        (None, Level::Warn, "a: b", "           - WARN  a: b\n"),
    ];
    for (step, level, text, expected) in rows {
        assert_eq!(record(step, level, text), expected);
    }
}

#[test]
fn a_line_of_the_guest_names_who_wrote_it() {
    let game = |process| TextSource::Game {
        process,
        channel: 1,
    };
    let rows = [
        (TextSource::Kernel, "a", "           3 TEXT  kernel: a\n"),
        (TextSource::Kernel, "", "           3 TEXT  kernel:\n"),
        (
            game(Some(0x100_0300)),
            "a: b",
            "           3 TEXT  game, process 0x1000300: a: b\n",
        ),
        (
            game(None),
            "a",
            "           3 TEXT  game, process unknown: a\n",
        ),
    ];
    for (source, text, expected) in rows {
        assert_eq!(guest_line(3, source, text), expected);
    }
}

#[test]
fn a_line_of_the_head_keeps_no_line_end() {
    assert_eq!(one_line("command: a\nb\tc"), "command: a\\nb\\tc");
}
