use super::*;

/// A device, a region and the bytes of the region.
type Region<'a> = (u64, u64, &'a [u8]);

fn sources(regions: &[Region<'_>]) -> SectorSources {
    let mut sources = SectorSources::default();
    for &(device, region, bytes) in regions {
        sources.set(device, region, Arc::new(SectorBytes(bytes.to_vec())));
    }
    sources
}

#[test]
fn two_sets_of_sources_are_equal_only_with_the_same_regions_and_the_same_bytes() {
    let sectors = [[1; 512], [2; 512]].concat();
    let swapped = [[2; 512], [1; 512]].concat();
    let longer = [[1; 512], [2; 512], [0; 512]].concat();
    let set = sources(&[(4, 2, &sectors)]);
    assert_eq!(set, sources(&[(4, 2, &sectors)]));
    let others: [(&str, &[Region<'_>]); 6] = [
        ("no source", &[]),
        ("two swapped sectors", &[(4, 2, &swapped)]),
        ("a longer source", &[(4, 2, &longer)]),
        ("another region", &[(4, 1, &sectors)]),
        ("another device", &[(3, 2, &sectors)]),
        ("one more region", &[(4, 2, &sectors), (4, 3, &sectors)]),
    ];
    for (what, other) in others {
        assert_ne!(set, sources(other), "{what}");
    }
}

#[test]
fn the_identities_name_each_source_ascending_by_device_and_region() {
    let set = sources(&[(4, 2, &[1; 512]), (4, 1, &[2; 512]), (3, 7, &[3; 512])]);
    let identity = |byte| SectorBytes(vec![byte; 512]).identity();
    assert_eq!(
        set.identities().collect::<Vec<_>>(),
        [
            (3, 7, identity(3)),
            (4, 1, identity(2)),
            (4, 2, identity(1))
        ]
    );
}
