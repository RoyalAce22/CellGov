use super::*;

#[test]
fn each_name_gives_its_short_name_and_the_change() {
    use NameChange::{Case, Lossy, None};
    // [OFW-4.93 lv2_kernel a:0x8000000000359370-0x800000000035946F] gives
    // the character of each row, and
    // [OFW-4.93 lv2_kernel a:0x80000000001D47A0-0x80000000001D48F8] the
    // result.
    let rows: &[(&str, &[u8; 11], NameChange)] = &[
        ("!#$%&'()-", b"!#$%&'()   ", Lossy),
        ("0123.7", b"0123    7  ", None),
        ("@^_`{}~-", b"@^_`{}~-   ", None),
        ("A", b"A          ", None),
        ("ABCDEFGH.TXT", b"ABCDEFGHTXT", None),
        ("ABCDEFGHI.TXT", b"ABCDEFGHTXT", Lossy),
        ("a b.txt", b"AB      TXT", Lossy),
        ("a+,;=[]b", b"A______B   ", Lossy),
        ("a.b.sprx", b"AB      SPR", Lossy),
        ("abc.TXT", b"ABC     TXT", Case),
        ("readme", b"README     ", Case),
        ("x.html", b"X       HTM", Lossy),
        ("z", b"Z          ", Case),
    ];
    for &(name, short, change) in rows {
        let converted = ShortName::of(name).expect(name);
        assert_eq!(&converted.to_bytes(), short, "{name}");
        assert_eq!(converted.change(), change, "{name}");
    }
}

#[test]
fn a_name_that_the_volume_cannot_hold_gives_no_short_name() {
    let characters = (0..0x20u8)
        .chain(*b"\"*/:<>?\\|\x7F")
        .map(|c| format!("a{}b", char::from(c)));
    let edges = ["", ".", "..", " a", ".a", "a ", "a.", "a\u{e9}b"].map(str::to_owned);
    for name in characters.chain(edges) {
        assert_eq!(ShortName::of(&name), None, "{name:?}");
    }
}

#[test]
fn a_numeric_tail_shortens_the_base_by_its_digits() {
    let long = ShortName::of("libsysutil.sprx").expect("a valid name");
    let short = ShortName::of("a b.c").expect("a valid name");
    // [OFW-4.93 lv2_kernel a:0x80000000001D5714-0x80000000001D5734]
    let rows: [(&ShortName, u32, &[u8; 11]); 6] = [
        (&long, 1, b"LIBSYS~1SPR"),
        (&long, 10, b"LIBSY~10SPR"),
        (&long, 999_999, b"L~999999SPR"),
        (&short, 1, b"AB~1    C  "),
        (&short, 99_999, b"AB~99999C  "),
        (&short, 999_999, b"A~999999C  "),
    ];
    for (name, number, expected) in rows {
        assert_eq!(name.with_tail(number).as_ref(), Some(expected), "{number}");
    }
    assert_eq!(long.with_tail(NUMERIC_TAIL_LIMIT), None);
}
