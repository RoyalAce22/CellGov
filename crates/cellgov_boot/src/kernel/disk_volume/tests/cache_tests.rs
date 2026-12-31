use super::*;

/// The number of sectors of region 2 of the disk.
const REGION: u64 = 0x3F_FFF8;

fn sectors(start: u64, count: usize) -> Vec<u8> {
    let mut bytes = vec![0xEE; count * 512];
    CacheVolume::empty().read(start, &mut bytes).unwrap();
    bytes
}

#[test]
fn the_volume_has_the_sizes_that_the_formatter_computes_for_the_region() {
    // [OFW-4.93 lv2_kernel a:0x80000000001D9764-0x80000000001D9794]
    // - 0x3FFFF8 - 32 = 4,194,264 sectors are left.
    // - 65,537 entries of 4 bytes take 513 sectors, and two such FATs leave
    //   4,193,238 sectors, which are 65,519 clusters of 64 sectors.
    // [OFW-4.93 lv2_kernel a:0x80000000001DAE58-0x80000000001DAEDC]
    // - 65,519 entries of 4 bytes take 512 sectors.
    let expected = Fat32BootSector {
        sectors_per_cluster: 64,
        sectors_per_fat: 512,
        total_sectors: 32 + 2 * 512 + 65_519 * 64,
    };
    assert_eq!(BOOT_SECTOR, expected);
}

#[test]
fn only_five_sectors_before_the_first_cluster_hold_more_than_zeros() {
    let (boot, info) = (BOOT_SECTOR.to_bytes(), fat32_info_sector());
    // The first cluster is the root directory: 64 sectors from 32 + 2 * 512.
    let count = 32 + 2 * 512 + 64;
    let mut expected = vec![0; count * 512];
    let first_entries = [
        0xF8, 0xFF, 0xFF, 0x0F, 0xFF, 0xFF, 0xFF, 0x0F, 0xFF, 0xFF, 0xFF, 0x0F,
    ];
    let parts = [
        (0, &boot[..]),
        (1, &info[..]),
        (6, &boot[..]),
        (7, &info[..]),
        (32, &first_entries[..]),
    ];
    for (sector, bytes) in parts {
        expected[sector * 512..][..bytes.len()].copy_from_slice(bytes);
    }
    assert!(sectors(0, count) == expected);
}

#[test]
fn a_read_of_any_range_gives_the_sectors_of_the_region_and_none_past_its_end() {
    let start = sectors(0, 40);
    for (first, count) in [(0, 1), (1, 1), (2, 4), (3, 4), (5, 3), (7, 26), (33, 7)] {
        let expected = &start[first * 512..][..count * 512];
        assert!(
            sectors(first as u64, count) == expected,
            "{count} from {first}"
        );
    }
    assert!(sectors(REGION - 2, 2) == [0; 1024]);
    for (first, sector) in [(REGION - 1, REGION), (REGION, REGION), (u64::MAX, u64::MAX)] {
        let read = CacheVolume::empty().read(first, &mut [0; 1024]);
        assert_eq!(read, Err(SectorSourceError::PastEnd { sector }), "{first}");
    }
}

#[test]
fn the_identity_is_the_digest_of_the_region_size_and_of_each_sector_with_content() {
    // Every other sector of the region holds zeros, so these bytes fix each
    // byte that the volume can give.
    let mut identified = REGION.to_le_bytes().to_vec();
    for sector in [0u64, 1, 6, 7, 32] {
        identified.extend(sector.to_le_bytes());
        identified.extend(sectors(sector, 1));
    }
    assert_eq!(CacheVolume::empty().identity(), sha256_of(&identified));
}
