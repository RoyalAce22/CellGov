use super::*;

#[test]
fn a_boot_sector_holds_the_formatters_template_and_the_size_of_the_volume() {
    // The formatter puts a total of at most 0xFFFF at byte 19, and a larger
    // one at byte 32
    // [OFW-4.93 lv2_kernel a:0x80000000001DBCEC-0x80000000001DBD90].
    // The FAT12 and FAT16 templates have the same bytes up to the type name.
    // [OFW-4.93 lv2_kernel a:0x80000000002E3FE8-0x80000000002E4025]
    let (fat12, fat16) = ((FatType::Fat12, b'2'), (FatType::Fat16, b'6'));
    let rows = [
        (fat12, 0x03EE, [0xEE, 0x03], [0; 4]),
        (fat16, 0x8000, [0x00, 0x80], [0; 4]),
        (fat16, 0xFFFF, [0xFF, 0xFF], [0; 4]),
        (fat16, 0x1_0000, [0; 2], [0, 0, 1, 0]),
        (fat16, 0x0102_0304, [0; 2], [4, 3, 2, 1]),
    ];
    for ((fat_type, digit), total_sectors, short, long) in rows {
        let sector = BootSector {
            fat_type,
            sectors_per_cluster: 8,
            sectors_per_fat: 0x1234,
            total_sectors,
        }
        .to_bytes();
        // The template of the kernel's formatter
        // [OFW-4.93 lv2_kernel a:0x80000000002E4028-0x80000000002E4065], with
        // the fields that the size of the volume gives.
        let mut expected = vec![0xE9, 0, 0];
        expected.extend([b' '; 8]);
        expected.extend([0x00, 0x02, 8, 1, 0, 2, 0x00, 0x02]);
        expected.extend(short);
        expected.extend([0xF8, 0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0]);
        expected.extend(long);
        expected.extend([0, 0, 0x29, 0, 0, 0, 0]);
        expected.extend(*b"NO NAME    FAT1");
        expected.extend([digit, b' ', b' ', b' ']);
        assert_eq!(expected.len(), 62);
        expected.resize(510, 0);
        expected.extend([0x55, 0xAA]);
        assert_eq!(sector.to_vec(), expected, "{total_sectors:#x} sectors");
    }
}
