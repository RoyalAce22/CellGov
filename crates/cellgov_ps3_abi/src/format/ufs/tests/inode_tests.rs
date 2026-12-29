use super::super::support::words;
use super::*;

#[test]
fn an_inode_holds_each_field_at_its_offset_and_zeros_elsewhere() {
    let inode = Inode {
        mode: MODE_DIRECTORY | 0o755,
        links: 3,
        size: 0x1_0000_0002,
        sectors: 0x3_0000_0004,
        direct: std::array::from_fn(|n| 0x100 + n as u64),
        indirect: [0x5_0000_0006, 0x201, 0x202],
    };
    let mut expected = vec![
        // di_mode and di_nlink, di_size, di_blocks and di_gen.
        (0, 0x41ED_0003),
        (16, 1),
        (20, 2),
        (24, 3),
        (28, 4),
        (80, 1),
    ];
    // di_db.
    expected.extend((0..12).map(|n| (116 + 8 * n, 0x100 + n as u32)));
    // di_ib.
    expected.extend([(208, 5), (212, 6), (220, 0x201), (228, 0x202)]);
    assert_eq!(words(&inode.to_bytes()), expected);
}
