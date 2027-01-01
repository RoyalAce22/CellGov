use super::*;

const KERNEL: TextSource = TextSource::Kernel;

fn game(process: Option<u32>, channel: u32) -> TextSource {
    TextSource::Game { process, channel }
}

#[test]
fn each_process_and_channel_has_lines_of_its_own() {
    let (one, other, unknown) = (
        game(Some(0x100_0300), 0),
        game(Some(0x100_0400), 0),
        game(None, 0),
    );
    let channel = game(Some(0x100_0300), 1);
    let mut open = OpenLines::default();
    for (source, text) in [
        (KERNEL, "lv2"),
        (one, "a"),
        (other, "b"),
        (channel, "c"),
        (unknown, "d"),
    ] {
        assert_eq!(open.add(source, text.as_bytes()), []);
    }
    let line = |source, text: &str| (source, text.to_owned());
    assert_eq!(
        open.add(other, b"2\n\nnext\r\nlast"),
        [line(other, "b2"), line(other, ""), line(other, "next")]
    );
    assert_eq!(open.add(KERNEL, b"(2)\n"), [line(KERNEL, "lv2(2)")]);
    let left = [
        line(unknown, "d"),
        line(one, "a"),
        line(channel, "c"),
        line(other, "last"),
    ];
    assert_eq!(open.take(), left);
    assert_eq!(open.take(), []);
    let names = left.map(|(source, _)| source.to_string());
    assert_eq!(
        names,
        [
            "game, process unknown",
            "game, process 0x1000300",
            "game, process 0x1000300",
            "game, process 0x1000400",
        ]
    );
    assert_eq!(KERNEL.to_string(), "kernel");
}

#[test]
fn a_line_shows_each_byte_and_a_character_can_come_in_two_writes() {
    let rows: [(&[u8], &str); 5] = [
        (b"a\x1b[0m\tb\0", r"a\x1b[0m\tb\x00"),
        ("\u{30bc}\u{30eb}".as_bytes(), "\u{30bc}\u{30eb}"),
        (b"a\xffb\xe3\x82", r"a\xffb\xe3\x82"),
        (b"a\rb\r", r"a\rb"),
        (b"", ""),
    ];
    for (bytes, expected) in rows {
        let mut open = OpenLines::default();
        for byte in bytes {
            assert_eq!(open.add(KERNEL, &[*byte]), []);
        }
        let found = open.add(KERNEL, b"\n");
        assert_eq!(found, [(KERNEL, expected.to_owned())], "{bytes:?}");
    }
}

#[test]
fn lines_with_no_end_go_out_when_they_are_too_long_together() {
    let mut open = OpenLines::default();
    let half = vec![b'a'; OPEN_BYTES / 2];
    assert_eq!(open.add(KERNEL, &half), []);
    assert_eq!(open.add(KERNEL, b"\n").len(), 1);
    assert_eq!(open.add(game(None, 1), &half), []);
    assert_eq!(open.add(game(None, 2), &half), []);
    let all = open.add(KERNEL, b"b");
    assert_eq!(all.len(), 3);
    assert_eq!(all[0], (KERNEL, "b".to_owned()));
    assert_eq!(open.take(), []);
}
