//! The place of each structure of the volume, and what the volume depends
//! on.

use std::fs::{File, FileTimes};
use std::time::{Duration, SystemTime};

use cellgov_install::manifest::sha256_of;
use cellgov_lv1::{SectorSource, SectorSourceError};
use cellgov_ps3_abi::format::fat::FAT16_MAX_CLUSTERS;
use cellgov_ps3_abi::lv1::flash_region::DEV_FLASH2_REGION;
use cellgov_ps3_abi::lv1::storage_device_read::{DEV_FLASH_REGION, FLASH_DEVICE_ID};
use cellgov_ps3_abi::lv1::storage_registration::registration;

use super::support::{pattern, put, sectors, tree, REGION};
use super::FlashVolume;

#[test]
fn the_boot_sector_has_the_sizes_that_the_kernels_formatter_computes_for_the_region() {
    let flash = registration("4.93").unwrap().device(FLASH_DEVICE_ID);
    let regions = flash.unwrap().regions;
    // The region whose size the other tests of the volume take.
    assert_eq!(regions[DEV_FLASH_REGION as usize].size, REGION);
    let root = tree([]);
    // The sectors per cluster, the clusters, the sectors per FAT and the total.
    let rows = [
        (
            DEV_FLASH_REGION,
            FlashVolume::of_tree(&root).unwrap(),
            (8, 51_081, 200, 409_081),
        ),
        (
            DEV_FLASH2_REGION,
            FlashVolume::empty_dev_flash2(),
            (1, 32_481, 127, 32_768),
        ),
    ];
    for (region, volume, sizes) in rows {
        // [OFW-4.93 lv2_kernel a:0x80000000001D9680-0x80000000001D96A8]
        let left = regions[region as usize].size - 1 - 32;
        // With fewer sectors, the formatter makes a FAT12 volume.
        // [OFW-4.93 lv2_kernel a:0x80000000001D96A0-0x80000000001D96B8]
        assert!(left >= 4085 + 2 * 16, "region {region}");
        // [OFW-4.93 lv2_kernel a:0x80000000001D8AA0-0x80000000001D8AE8]
        let fat_estimate = |per: u64| (left - (254 * per + 2)).div_ceil(256 * per + 2) + 1;
        let clusters = |per: u64| (left - 2 * fat_estimate(per)) / per;
        // [OFW-4.93 lv2_kernel a:0x80000000001D9850-0x80000000001D98B8]
        let mut per_cluster = 1;
        // [OFW-4.93 lv2_kernel a:0x80000000001756C0-0x80000000001756D0]
        assert_eq!(FAT16_MAX_CLUSTERS, 0xFFF4);
        while clusters(per_cluster) > u64::from(FAT16_MAX_CLUSTERS) {
            per_cluster *= 2;
        }
        let clusters = clusters(per_cluster);
        // [OFW-4.93 lv2_kernel a:0x80000000001DBDD0-0x80000000001DBDF4]
        let fat = (2 * clusters).div_ceil(512);
        // [OFW-4.93 lv2_kernel a:0x80000000001DBCD0-0x80000000001DBD10]
        let total = 1 + 2 * fat + 32 + per_cluster * clusters;
        assert_eq!(
            (per_cluster, clusters, fat, total),
            sizes,
            "region {region}"
        );

        let boot = sectors(&volume, 0, 1);
        assert_eq!(u64::from(boot[13]), per_cluster, "region {region}");
        assert_eq!(boot[22..24], (fat as u16).to_le_bytes(), "region {region}");
        // [OFW-4.93 lv2_kernel a:0x80000000001DBCEC-0x80000000001DBD90]
        let (short, long) = match total {
            0..=0xFFFF => (total as u16, 0),
            _ => (0, total as u32),
        };
        assert_eq!(boot[19..21], short.to_le_bytes(), "region {region}");
        assert_eq!(boot[32..36], long.to_le_bytes(), "region {region}");
    }
}

/// The first `count` clusters of `volume` from cluster 2, each without the
/// zeros at its end.
fn first_clusters(volume: &FlashVolume, count: usize) -> Vec<Vec<u8>> {
    let bytes = sectors(volume, 433, 8 * count);
    let cut = |cluster: &[u8]| {
        let end = cluster.iter().rposition(|&b| b != 0).map_or(0, |at| at + 1);
        cluster[..end].to_vec()
    };
    bytes.chunks(4096).map(cut).collect()
}

#[test]
fn files_and_directories_take_rising_clusters_depth_first_in_the_order_of_their_names() {
    let long = pattern(4097);
    let root = tree([
        ("Z", &b"upper case comes first"[..]),
        ("b/INNER/X", b"x"),
        ("b/Y", b"y"),
        ("a", &long),
        ("c", b"c"),
    ]);
    let volume = FlashVolume::of_tree(&root).unwrap();
    // Z 2, a 3 and 4, b 5, b/INNER 6, b/INNER/X 7, b/Y 8, c 9.
    let mut fat = vec![0xF8, 0xFF, 0xFF, 0xFF];
    for next in [0xFFFFu16, 4, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF] {
        fat.extend(next.to_le_bytes());
    }
    fat.resize(200 * 512, 0);
    assert!(sectors(&volume, 1, 200) == fat, "the first FAT");
    assert!(sectors(&volume, 201, 200) == fat, "the second FAT");

    let entry = |name: &[u8; 11], attribute: u8, cluster: u8, size: u8| {
        let mut entry = name.to_vec();
        entry.extend([attribute, 0, 0, 0, 0, 0x21, 0, 0x21, 0, 0, 0, 0, 0]);
        entry.extend([0x21, 0, cluster, 0, size, 0, 0, 0]);
        entry
    };
    let clusters = first_clusters(&volume, 9);
    let trimmed = |entries: &[Vec<u8>]| {
        let mut bytes = entries.concat();
        bytes.truncate(bytes.iter().rposition(|&b| b != 0).unwrap() + 1);
        bytes
    };
    assert_eq!(clusters[0], b"upper case comes first");
    assert_eq!(clusters[1], long[..4096]);
    assert_eq!(clusters[2], long[4096..]);
    let b = [
        entry(b".          ", 0x10, 5, 0),
        entry(b"..         ", 0x10, 0, 0),
        entry(b"INNER      ", 0x10, 6, 0),
        entry(b"Y          ", 0x24, 8, 1),
    ];
    assert_eq!(clusters[3], trimmed(&b));
    let inner = [
        entry(b".          ", 0x10, 6, 0),
        entry(b"..         ", 0x10, 5, 0),
        entry(b"X          ", 0x24, 7, 1),
    ];
    assert_eq!(clusters[4], trimmed(&inner));
    assert_eq!(
        clusters[5..],
        [&b"x"[..], b"y", b"c", b""].map(<[u8]>::to_vec)
    );
    let root_directory = sectors(&volume, 401, 32);
    assert_eq!(root_directory[..32], entry(b"Z          ", 0x24, 2, 22));
}

#[test]
fn a_read_of_any_range_gives_the_bytes_of_the_whole_volume() {
    let bytes = pattern(5 * 4096 + 1);
    let root = tree([("a", &b"a"[..]), ("b", &bytes), ("c/d", b"d")]);
    let volume = FlashVolume::of_tree(&root).unwrap();
    // Clusters 2 to 10 hold the tree, and the sectors after them are free.
    let whole = sectors(&volume, 0, 433 + 8 * 11);
    assert!(whole[(433 + 8 * 9) * 512..].iter().all(|&b| b == 0));
    let ranges = [
        (0, 1),
        (1, 64),
        (200, 2),
        (400, 40),
        (432, 89),
        (440, 3),
        (447, 11),
    ];
    for (start, count) in ranges {
        let at = start as usize * 512;
        let expected = &whole[at..at + count * 512];
        assert!(
            sectors(&volume, start, count) == expected,
            "{start}, {count}"
        );
    }
}

#[test]
fn the_sectors_after_the_volume_are_zeros_up_to_the_end_of_the_region() {
    let root = tree([]);
    let volume = FlashVolume::of_tree(&root).unwrap();
    assert!(sectors(&volume, 409_080, 8).iter().all(|&b| b == 0));
    let past = Err(SectorSourceError::PastEnd { sector: REGION });
    assert_eq!(volume.read(REGION - 1, &mut [0; 1024]), past);
    assert_eq!(volume.read(REGION, &mut [0; 512]), past);
    let far = Err(SectorSourceError::PastEnd { sector: u64::MAX });
    assert_eq!(volume.read(u64::MAX, &mut [0; 512]), far);
}

#[test]
fn the_identity_is_the_digest_of_the_head_and_of_each_cluster_in_use() {
    let bytes = pattern(4097);
    let root = tree([("d/f", &bytes[..])]);
    let volume = FlashVolume::of_tree(&root).unwrap();
    let mut identified = REGION.to_le_bytes().to_vec();
    identified.extend(sectors(&volume, 0, 433));
    for cluster in 0..3 {
        identified.extend(sha256_of(&sectors(&volume, 433 + 8 * cluster, 8)));
    }
    assert_eq!(volume.identity(), sha256_of(&identified));
}

#[test]
fn only_the_names_and_the_bytes_of_the_files_change_the_volume() {
    let files = [("b/c", &b"c"[..]), ("a", b"a"), ("b/d", b"d"), ("e", b"")];
    let first = tree(files);
    let volume = FlashVolume::of_tree(&first).unwrap();

    let mut backwards = files;
    backwards.reverse();
    let second = tree(backwards);
    put(&second, "firmware.toml", b"a manifest of another install");
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let file = File::options().write(true).open(second.join("a")).unwrap();
    file.set_times(FileTimes::new().set_modified(old)).unwrap();
    drop(file);
    let same = FlashVolume::of_tree(&second).unwrap();
    assert_eq!(same.identity(), volume.identity());
    assert!(sectors(&same, 0, 500) == sectors(&volume, 0, 500));

    let changes = [("a", &b"A"[..]), ("b/f", b""), ("e", b"e"), ("g/", b"")];
    for (path, bytes) in changes {
        let changed = tree(files);
        put(&changed, path, bytes);
        let changed = FlashVolume::of_tree(&changed).unwrap();
        assert_ne!(changed.identity(), volume.identity(), "{path}");
    }
}
