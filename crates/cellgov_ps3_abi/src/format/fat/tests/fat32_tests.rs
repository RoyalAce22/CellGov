use super::*;

#[test]
fn a_fat32_boot_sector_holds_the_formatters_template_and_the_size_of_the_volume() {
    let sector = Fat32BootSector {
        sectors_per_cluster: 64,
        sectors_per_fat: 0x0506_0708,
        total_sectors: 0x0102_0304,
    }
    .to_bytes();
    // The template of the kernel's formatter
    // [OFW-4.93 lv2_kernel a:0x80000000002E4068-0x80000000002E40C1], with the
    // fields that the size of the volume gives.
    let mut expected = vec![0xE9, 0, 0];
    expected.extend([b' '; 8]);
    expected.extend([0x00, 0x02, 64, 32, 0, 2, 0, 0, 0, 0, 0xF8, 0, 0]);
    expected.extend([0; 8]);
    expected.extend([4, 3, 2, 1, 8, 7, 6, 5]);
    expected.extend([0, 0, 0, 0, 2, 0, 0, 0, 1, 0, 6, 0]);
    expected.extend([0; 14]);
    expected.extend([0x29, 0, 0, 0, 0]);
    expected.extend(*b"NO NAME    FAT32   ");
    assert_eq!(expected.len(), 90);
    expected.resize(510, 0);
    expected.extend([0x55, 0xAA]);
    assert_eq!(sector.to_vec(), expected);
}

#[test]
fn a_fat32_information_sector_holds_its_three_signatures_and_no_known_count() {
    // [OFW-4.93 lv2_kernel a:0x80000000002E3C68-0x80000000002E3E67]
    let mut expected = vec![0x52, 0x52, 0x61, 0x41];
    expected.resize(484, 0);
    expected.extend([0x72, 0x72, 0x41, 0x61]);
    expected.extend([0xFF; 8]);
    expected.resize(510, 0);
    expected.extend([0x55, 0xAA]);
    assert_eq!(fat32_info_sector().to_vec(), expected);
}
