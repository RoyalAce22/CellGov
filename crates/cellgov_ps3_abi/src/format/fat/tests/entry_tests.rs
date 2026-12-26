use super::*;

#[test]
fn a_short_entry_holds_each_field_at_its_byte() {
    let entry = ShortEntry {
        name: *b"NAME    EXT",
        attribute: ATTRIBUTE_ARCHIVE,
        date: 0x1234,
        first_cluster: 0x5678,
        size: 0x9ABC_DEF0,
    };
    let mut expected = b"NAME    EXT".to_vec();
    expected.extend([
        0x20, 0, 0, 0, 0, 0x34, 0x12, 0x34, 0x12, 0, 0, 0, 0, 0x34, 0x12,
    ]);
    expected.extend([0x78, 0x56, 0xF0, 0xDE, 0xBC, 0x9A]);
    assert_eq!(entry.to_bytes().to_vec(), expected);
}

/// A long name entry with the words of `text`, where `$` stands for the word
/// 0 and `#` for 0xFFFF.
fn part(first: u8, checksum: u8, text: &[u8; 13]) -> Vec<u8> {
    let word = |c: &u8| match c {
        b'$' => [0, 0],
        b'#' => [0xFF, 0xFF],
        c => [*c, 0],
    };
    let words = |range: std::ops::Range<usize>| text[range].iter().flat_map(word);
    let mut entry = vec![first];
    entry.extend(words(0..5));
    entry.extend([0x0F, 0, checksum]);
    entry.extend(words(5..11));
    entry.extend([0, 0]);
    entry.extend(words(11..13));
    entry
}

#[test]
fn a_long_name_takes_one_entry_for_13_characters_with_the_last_part_first() {
    let short = b"LONGNA~1TXT";
    // The kernel's own loop over the 11 bytes
    // [OFW-4.93 lv2_kernel a:0x8000000000169BF4-0x8000000000169C28].
    let checksum = short.iter().fold(0u32, |sum, &byte| {
        ((sum >> 1) | ((sum & 1) << 7)).wrapping_add(u32::from(byte)) & 0xFF
    }) as u8;
    assert_eq!(long_name_checksum(short), checksum);
    let rows: [(&str, Vec<Vec<u8>>); 4] = [
        ("abc", vec![part(0x41, checksum, b"abc$#########")]),
        ("abcdefghijkl", vec![part(0x41, checksum, b"abcdefghijkl$")]),
        (
            "abcdefghijklm",
            vec![part(0x41, checksum, b"abcdefghijklm")],
        ),
        (
            "abcdefghijklmn",
            vec![
                part(0x42, checksum, b"n$###########"),
                part(0x01, checksum, b"abcdefghijklm"),
            ],
        ),
    ];
    for (name, expected) in rows {
        let entries: Vec<_> = long_name_entries(name, short)
            .iter()
            .map(|entry| entry.to_vec())
            .collect();
        assert_eq!(entries, expected, "{name}");
        assert_eq!(long_name_entry_count(name), expected.len(), "{name}");
    }
}
