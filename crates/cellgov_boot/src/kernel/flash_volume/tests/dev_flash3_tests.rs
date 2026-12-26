//! The FAT12 volume of a `dev_flash3` tree.

use cellgov_lv1::{SectorSource, SectorSourceError};
use cellgov_ps3_abi::lv1::flash_region::DEV_FLASH3_REGION;
use cellgov_ps3_abi::lv1::storage_device_read::FLASH_DEVICE_ID;
use cellgov_ps3_abi::lv1::storage_registration::registration;

use super::support::{mount, pattern, sectors, tree, REGION_4};
use super::{FlashVolume, FlashVolumeError};

#[test]
fn the_boot_sector_has_the_sizes_that_the_kernels_formatter_computes_for_region_4() {
    let flash = registration("4.93").unwrap().device(FLASH_DEVICE_ID);
    let region = flash.unwrap().regions[DEV_FLASH3_REGION as usize].size;
    assert_eq!(region, REGION_4);
    // [OFW-4.93 lv2_kernel a:0x80000000001D9680-0x80000000001D96A8]
    let left = region - 1 - 32;
    // [OFW-4.93 lv2_kernel a:0x80000000001D96A0-0x80000000001D96B8]
    let fat12_limit = 4085 + 2 * ((512 + 8173) / 512);
    assert!(left < fat12_limit, "{left}");
    // [OFW-4.93 lv2_kernel a:0x80000000001D96BC-0x80000000001D96D4]
    let clusters = left - 2 * ((512 + 6128) / 512);
    assert!(clusters <= 0xFF4, "{clusters}");
    // [OFW-4.93 lv2_kernel a:0x80000000001DB290-0x80000000001DB2A0]
    // [OFW-4.93 lv2_kernel a:0x80000000001DB484-0x80000000001DB4B0]
    let fat = (clusters + clusters / 2).div_ceil(512);
    // [OFW-4.93 lv2_kernel a:0x80000000001DB2DC-0x80000000001DB440]
    let total = 1 + 2 * fat + 32 + clusters;
    assert_eq!((clusters, fat, total), (967, 3, 1006));

    let root = tree([("a", &b"a"[..])]);
    let boot = sectors(&FlashVolume::of_dev_flash3_tree(&root).unwrap(), 0, 1);
    assert_eq!(boot[13], 1, "the sectors per cluster");
    assert_eq!(boot[19..21], (total as u16).to_le_bytes());
    assert_eq!(boot[22..24], (fat as u16).to_le_bytes());
    assert_eq!(boot[32..36], [0; 4]);
    assert_eq!(boot[54..62], *b"FAT12   ");
}

#[test]
fn an_independent_reader_finds_each_name_and_byte_of_a_dev_flash3_tree() {
    let clusters = pattern(5 * 512 + 3);
    let files = [
        ("a/list/ONE", &clusters[..]),
        ("a/list/TWO", &clusters[1..]),
        ("a/other/a long name.bin", b"long"),
        // Only the tree of /dev_flash has a manifest of CellGov.
        ("firmware.toml", b"a file as any other"),
        ("none", b""),
    ];
    let root = tree(files);
    let volume = FlashVolume::of_dev_flash3_tree(&root).unwrap();
    let reader = mount(&volume, REGION_4);
    assert_eq!(reader.entry_bits(), 12);
    let found: Vec<_> = (reader.entries().into_iter())
        .map(|entry| (entry.path, entry.content))
        .collect();
    let file = |path: &str| {
        let (_, bytes) = files.iter().find(|(name, _)| *name == path).unwrap();
        (path.to_owned(), Some(bytes.to_vec()))
    };
    let directory = |path: &str| (path.to_owned(), None);
    let expected = [
        directory("a"),
        directory("a/list"),
        file("a/list/ONE"),
        file("a/list/TWO"),
        directory("a/other"),
        file("a/other/a long name.bin"),
        file("firmware.toml"),
        file("none"),
    ];
    assert_eq!(found, expected);
}

#[test]
fn each_fat_holds_the_chains_in_12_bits_and_the_first_cluster_is_at_sector_39() {
    let bytes = pattern(4 * 512);
    let root = tree([("a", &bytes[..]), ("b", b"b")]);
    let volume = FlashVolume::of_dev_flash3_tree(&root).unwrap();
    // a: 2 -> 3 -> 4 -> 5, end; b: 6, end.
    let mut fat = vec![
        0xF8, 0xFF, 0xFF, 0x03, 0x40, 0x00, 0x05, 0xF0, 0xFF, 0xFF, 0x0F,
    ];
    fat.resize(3 * 512, 0);
    assert_eq!(sectors(&volume, 1, 3), fat, "the first FAT");
    assert_eq!(sectors(&volume, 4, 3), fat, "the second FAT");
    assert_eq!(sectors(&volume, 39, 4), bytes);
    let mut last = vec![0; 512];
    last[0] = b'b';
    assert_eq!(sectors(&volume, 43, 1), last);
    // The free clusters end at sector 1,005, and the region at 1,023.
    let free = sectors(&volume, 44, 1024 - 44);
    assert!(free.iter().all(|&b| b == 0));
    let past = Err(SectorSourceError::PastEnd { sector: REGION_4 });
    assert_eq!(volume.read(REGION_4 - 1, &mut [0; 1024]), past);
}

#[test]
fn a_dev_flash3_tree_without_a_file_gives_no_volume() {
    let entry = tree([("empty/", &b""[..]), ("directories/d/", b""), ("file", b"")]);
    for name in ["absent", "empty", "directories", "file"] {
        let root = entry.join(name);
        let error = FlashVolume::of_dev_flash3_tree(&root).unwrap_err();
        assert!(
            matches!(&error, FlashVolumeError::NoDevFlash3 { tree } if *tree == root),
            "{name}: {error}"
        );
    }
}
