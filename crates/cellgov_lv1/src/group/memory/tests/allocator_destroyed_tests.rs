use std::collections::BTreeSet;

use super::*;
use crate::{LogicalSpe, SpeChange};

/// 512 KB: the size of a logical SPE's area.
const AREA: u64 = 0x8_0000;

fn address(size: u64, counter: u64) -> u64 {
    region_address(size, counter).expect("an address")
}

/// The groups after the hypervisor constructs SPE 0x10 and then destroys
/// it. The area is at counter value 4 and the shadow page at counter value 5.
fn destroyed_spe() -> (GroupStates, u64, u64) {
    let mut groups = GroupStates::default();
    let (area, shadow) = (address(AREA, 4), address(0x1000, 5));
    groups.apply(
        SpeChange::Constructed(LogicalSpe {
            id: 0x10,
            spe_type: 1,
            vas_id: 2,
            area,
            shadow,
            shadow_real: 0,
        })
        .into(),
    );
    groups.apply(SpeChange::Destructed(0x10).into());
    (groups, area, shadow)
}

#[test]
fn a_destroyed_spe_s_area_and_shadow_are_kept_apart_from_the_held_regions() {
    let (groups, area, shadow) = destroyed_spe();
    assert_eq!(
        HeldRegions::of(&groups),
        HeldRegions {
            held: BTreeSet::new(),
            destroyed: BTreeSet::from([area, shadow]),
        }
    );
}

#[test]
fn a_region_at_a_destroyed_spe_s_area_address_is_refused() {
    let (groups, area, _) = destroyed_spe();
    let held = HeldRegions::of(&groups);
    assert_eq!(
        place(AREA, 4, 2, &held),
        Err(NoPlacement::DestroyedSpeRegion)
    );
    assert_eq!(
        place(AREA, 6, 2, &held),
        Ok(Placement {
            address: address(AREA, 6),
            counter: 6
        })
    );
    assert_ne!(address(AREA, 6), area);
}

#[test]
fn a_skip_past_a_held_region_onto_a_destroyed_shadow_address_is_refused() {
    let (mut groups, _, shadow) = destroyed_spe();
    let held_page = address(0x1000, 4);
    groups.apply(
        crate::MemoryChange::Region(crate::MemoryRegion {
            lpar_address: held_page,
            size: 0x1000,
            page_size_exp: 12,
            unit_id: 1,
            counter: 4,
        })
        .into(),
    );
    let held = HeldRegions::of(&groups);
    assert!(held.holds(held_page));
    assert!(held.is_destroyed(shadow));
    assert_eq!(
        place(0x1000, 4, 2, &held),
        Err(NoPlacement::DestroyedSpeRegion)
    );
}
