use std::path::Path;

use super::*;
use crate::mask::CommandLine;

/// A cleaner for this process that also knows the user `Ada Example`.
fn cleaner() -> Cleaner {
    cleaner_for(&["Ada Example"])
}

fn cleaner_for(users: &[&str]) -> Cleaner {
    let mut mask = Mask::of_process(Path::new("store"), &[], &CommandLine::default());
    mask.also_hide(
        &users
            .iter()
            .map(|user| user.to_string())
            .collect::<Vec<_>>(),
    );
    Cleaner::new(mask)
}

/// An invented identifier in the form of a PSID.
const ID: &str = "7A6B5C4D3E2F1A0B9C8D7E6F5A4B3C2D";

#[test]
fn a_line_of_the_guest_loses_identifiers_and_host_paths_and_keeps_its_other_text() {
    let id = |digits: usize, between: &str| {
        let parts: Vec<&str> = (0..ID.len() / digits)
            .map(|part| &ID[part * digits..][..digits])
            .collect();
        parts.join(between)
    };
    let sha1 = "0123456789abcdef0123456789abcdef01234567";
    let zeros = "0, ".repeat(11);
    let ascii = "z".repeat(LINE_BYTES);
    let rows: [(&str, String, &str); 57] = [
        (
            "plain text",
            "lv2(2): ready, 12 modules".into(),
            "lv2(2): ready, 12 modules",
        ),
        ("a tab and a line end", "a\tb\r".into(), "a\tb\\x0d"),
        ("the zero of a C string", "two\0".into(), "two\\x00"),
        (
            "other letters",
            "\u{e9}t\u{e9}".into(),
            "\\xc3\\xa9t\\xc3\\xa9",
        ),
        ("a color", "\x1b[1;32mok\x1b[0m 5".into(), " ok  5"),
        ("a labeled identifier", format!("psid={ID}"), "psid=<id>"),
        ("one with no label", format!("x {ID} y"), "x <hex> y"),
        ("one inside a word", format!("id_{ID}_z"), "id_<hex>_z"),
        ("one in a longer word", format!("zz{ID}zz"), "zz<hex>zz"),
        ("a longer number", sha1.into(), "<hex>"),
        (
            "two numbers of 64 bits",
            format!("0x{}", id(16, " 0x")),
            "<hex>",
        ),
        ("numbers of 32 bits", id(8, ":"), "<hex>"),
        ("numbers of 16 bits", id(4, "-"), "<hex>"),
        ("bytes", format!("[{}]", id(2, " ")), "[<hex>]"),
        ("bytes of C", format!("{{0x{}}}", id(2, ", 0x")), "{<hex>}"),
        (
            "bytes of a string of C",
            format!("\"\\x{}\"", id(2, "\\x")),
            "\"<hex>\"",
        ),
        ("bytes with dots", id(2, "."), "<hex>"),
        ("bytes with slashes", id(2, "/"), "<hex>"),
        ("bytes with underscores", id(2, "_"), "<hex>"),
        ("bytes with bullets", id(2, "\u{2022}"), "<hex>"),
        ("bytes in brackets", format!("[{}]", id(2, "][")), "[<hex>]"),
        (
            "bytes in quotes",
            format!("\"{}\"", id(2, "\", \"")),
            "\"<hex>\"",
        ),
        (
            "a list of fractions",
            "10.25, 33.50, 12.75, 14.00".into(),
            "10.25, 33.50, 12.75, 14.00",
        ),
        ("half of the bytes", id(2, " ")[..23].into(), "<hex>"),
        ("bytes in decimal", format!("[{zeros}255]"), "[<hex>]"),
        (
            "bytes with no leading zeros",
            "0 0 0 1 0 85 0 9 14 1c 2f 2e".into(),
            "<hex>",
        ),
        (
            "a labeled half",
            format!("IDPS high {}", &id(16, "")[..16]),
            "IDPS <id>",
        ),
        (
            "a label with no value",
            "PSID is not there".into(),
            "PSID is not there",
        ),
        (
            "a MAC address",
            "eth0 02:11:22:33:44:55 up 100".into(),
            "eth0 <mac> up 100",
        ),
        (
            "one after a color",
            "\x1b[32m02:11:22:33:44:55".into(),
            " <mac>",
        ),
        (
            "one with no leading zeros",
            "at 2:11:22:33:4:55, 5".into(),
            "at <hex>, 5",
        ),
        ("one in three parts", "0211.2233.4455".into(), "<hex>"),
        ("one in two parts", "021122-334455".into(), "<hex>"),
        (
            "words of 64 bits with no leading zeros",
            "id 0x100850009 0x1C2F2E0B9C8D7E6F".into(),
            "id <hex>",
        ),
        (
            "words of 32 bits with no leading zeros",
            "1 85000b 14001234 6789abcd".into(),
            "<hex>",
        ),
        (
            "a joined identifier with no leading zeros",
            "1008500091C2F2E0B9C8D7E6F".into(),
            "<hex>",
        ),
        (
            "a dump with a column of text",
            format!("10: {}  |zk\\M>/..|", id(2, " ")),
            "<hex>",
        ),
        (
            "a dump of words with a column of text",
            format!("at {}  zk\\M>/..", id(4, " ")),
            "at <hex>",
        ),
        ("three sizes", "1920 1080 1440".into(), "1920 1080 1440"),
        (
            "three addresses",
            "0x80000000 0x80001000 0x80002000".into(),
            "0x80000000 0x80001000 0x80002000",
        ),
        ("one with spaces", "02 11 22 33 44 55".into(), "<hex>"),
        ("one with no label", "at 021122334455".into(), "at <hex>"),
        (
            "two with no label or separator",
            "at 021122334455 021122334466".into(),
            "at <hex>",
        ),
        (
            "a path of the host",
            "open /srv/Example Owner/x.iso".into(),
            "open <path>/x.iso",
        ),
        (
            "one with no separator",
            "MAC addr: 021122334455".into(),
            "MAC <id>",
        ),
        (
            "a word with mac in it",
            "macro 12, stomach 3, imac 4".into(),
            "macro 12, stomach 3, imac 4",
        ),
        (
            "a labeled half of a MAC address",
            "macaddr 021122".into(),
            "mac <id>",
        ),
        ("an IPv4 address", "at 192.0.2.7:80".into(), "at <host>:80"),
        ("a user", "hello Ada Example!".into(), "hello <user>!"),
        (
            "a register",
            "r3=0x0123456789abcdef".into(),
            "r3=0x0123456789abcdef",
        ),
        (
            "two registers",
            "0x80000000 0x80001000".into(),
            "0x80000000 0x80001000",
        ),
        ("five bytes", "02 11 22 33 44".into(), "02 11 22 33 44"),
        (
            "a date and a time",
            "2026-12-25 20:37:18".into(),
            "2026-12-25 20:37:18",
        ),
        ("the longest line", ascii.clone(), &ascii),
        (
            "a longer line",
            format!("{ascii}a"),
            "<line of 8193 bytes: left out>",
        ),
        (
            "a half sequence",
            "\x1b[3".into(),
            "<line of 3 bytes: left out>",
        ),
        ("UTF-16", "7\0A\0".into(), "<line of 4 bytes: left out>"),
    ];
    for (row, line, expected) in rows {
        assert_eq!(cleaner().guest_line(line.as_bytes()), expected, "{row}");
    }
    let no_text = cleaner().guest_line(&[0x7a, 0x6b, 0x9c, 0xd0]);
    assert_eq!(no_text, "<line of 4 bytes: left out>");
}

#[test]
fn a_line_of_the_report_loses_each_dump_and_keeps_registers_addresses_and_hashes() {
    let hash = "0123456789abcdef".repeat(4);
    let bytes = "ab ".repeat(6);
    let rows = [
        (
            "    0x00002000  raw=<bytes 4: 0x60000000>  Ori".to_string(),
            "    0x00002000  raw=<bytes 4: left out>  Ori",
        ),
        (
            "[r3=0x10]: <bytes 9: \"a\\x3eb\"> (+55 more) <bytes 2: 00 11>".to_string(),
            "[r3=0x10]: <bytes 9: left out> (+55 more) <bytes 2: left out>",
        ),
        ("a <bytes 16: 00 11 2".to_string(), "a <bytes 16: left out>"),
        (format!("mem: {bytes}|"), "mem: <hex> |"),
        (
            format!("id {ID}, sha {hash}"),
            &format!("id <hex>, sha {hash}"),
        ),
        (format!("ids {ID}, {ID}"), "ids <hex>"),
        (
            "a <bytes +4: b> <bytes : d> <bytes 2: 00 11>".to_string(),
            "a <bytes +4: b> <bytes : d> <bytes 2: left out>",
        ),
        (
            "r0 =0x0123456789abcdef  r1 =0x0123456789abcdef".to_string(),
            "r0 =0x0123456789abcdef  r1 =0x0123456789abcdef",
        ),
        (
            "ended at pc 0x0000000000000100 0x0000000000000104".to_string(),
            "ended at pc 0x0000000000000100 0x0000000000000104",
        ),
        (
            format!("elf: <home>/a, Ada Example, 02:11:22:33:44:55, PSID {ID}"),
            "elf: <home>/a, <user>, <mac>, PSID <id>",
        ),
        ("a\x01b".to_string(), "<line of 3 bytes: left out>"),
    ];
    for (line, expected) in rows {
        assert_eq!(cleaner().report_line(line.as_bytes()), expected);
    }
}

#[test]
fn a_line_where_the_name_of_a_user_is_in_an_identifier_or_its_label_is_left_out() {
    let mut cleaner = cleaner_for(&["mac", "11", "Big Mac 99"]);
    let rows = [
        ("hello 11, mac", "hello <user>, <user>"),
        ("at 02 11 22 33 44 55", "<line of 20 bytes: left out>"),
        ("MAC 0211 2233 4455", "<line of 18 bytes: left out>"),
        ("hello Big Mac 99", "<line of 16 bytes: left out>"),
    ];
    for (line, expected) in rows {
        assert_eq!(cleaner.guest_line(line.as_bytes()), expected);
    }
    let bytes = "at 02 11 22 33 44 55 <bytes 4: 0x60000000>";
    let left_out = "<line of 42 bytes: left out>";
    assert_eq!(cleaner.report_line(bytes.as_bytes()), left_out);
    assert_eq!(cleaner.memory, LeftOut::default());
}

#[test]
fn a_summary_counts_each_mark_and_all_that_is_left_out() {
    let mut cleaner = cleaner();
    assert_eq!(cleaner.summary(""), ["masked    nothing"]);
    let body = [
        cleaner.report_line(b"raw=<bytes 4: 0x60000000> <bytes 16: 00>"),
        cleaner.guest_line(b"\x1b[1mAda Example\x1b[0m, Ada Example, 02:11:22:33:44:55"),
        cleaner.guest_line(b"\x01\x02\x03"),
    ];
    let expected = [
        "masked    <user> (2), the name of a user",
        "masked    <mac> (1), a MAC address",
        "left out  dumps of guest memory (2), 20 bytes",
        "left out  lines that CellGov cannot check (1), 3 bytes",
        "left out  terminal codes, such as colors (2)",
    ];
    assert_eq!(cleaner.summary(&body.join("\n")), expected);
}
