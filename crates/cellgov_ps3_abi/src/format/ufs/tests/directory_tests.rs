use super::*;

/// The place, the inode, the length, the kind and the name bytes of each
/// entry of `bytes`.
fn heads(bytes: &[u8]) -> Vec<(usize, u32, u16, u8, u8)> {
    let mut heads = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let inode = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        let length = u16::from_be_bytes([bytes[at + 4], bytes[at + 5]]);
        assert_ne!(length, 0, "the length at {at}");
        heads.push((at, inode, length, bytes[at + 6], bytes[at + 7]));
        at += usize::from(length);
    }
    heads
}

#[test]
fn no_entry_crosses_a_part_and_the_last_one_runs_to_its_end() {
    let long = [b'l'; NAME_LIMIT];
    let fills = [b'f'; 215];
    let entry = |inode, kind, name| DirectoryEntry { inode, kind, name };
    let entries = [
        entry(2, EntryKind::Directory, &b"."[..]),
        entry(2, EntryKind::Directory, b".."),
        entry(3, EntryKind::File, &long),
        entry(4, EntryKind::Directory, &fills),
        entry(5, EntryKind::File, &long),
        entry(6, EntryKind::File, &long),
        entry(7, EntryKind::File, b"abcd"),
        entry(8, EntryKind::File, b"abc"),
    ];
    let bytes = directory_bytes(&entries);
    let expected = [
        (0, 2, 12, 4, 1),
        (12, 2, 12, 4, 2),
        (24, 3, 264, 8, 255),
        // The entry ends its part with no space left.
        (288, 4, 224, 4, 215),
        (512, 5, 512, 8, 255),
        (1024, 6, 264, 8, 255),
        (1288, 7, 16, 8, 4),
        (1304, 8, 232, 8, 3),
    ];
    assert_eq!(bytes.len(), 1536);
    assert_eq!(heads(&bytes), expected);
    let mut names = vec![0; bytes.len()];
    for (entry, head) in entries.iter().zip(expected) {
        names[head.0 + 8..][..entry.name.len()].copy_from_slice(entry.name);
        names[head.0..][..8].copy_from_slice(&bytes[head.0..][..8]);
    }
    assert!(bytes == names, "a byte after a name is not 0");
}

#[test]
fn a_directory_with_no_name_has_one_part() {
    let dot = |name| DirectoryEntry {
        inode: 2,
        kind: EntryKind::Directory,
        name,
    };
    let bytes = directory_bytes(&[dot(b"."), dot(b"..")]);
    assert_eq!(bytes.len(), 512);
    assert_eq!(heads(&bytes), [(0, 2, 12, 4, 1), (12, 2, 500, 4, 2)]);
}
