use super::tests::{after_boot_ports, memory, request};
use super::*;
use crate::group::spe::shadow::{region_page, SpeRegionPage, SHADOW_STORAGE_BASE};
use crate::{Hypervisor, StateChange};
use cellgov_event::UnitId;
use cellgov_mem::lanes::{contribution, LaneIndex};
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_N, PTE_PP};
use cellgov_ps3_abi::lv1::call::DESTRUCT_LOGICAL_SPE;
use cellgov_ps3_abi::lv1::page_table::PTE_M;
use cellgov_ps3_abi::lv1::spe::WRITE_HTAB_DEAD_SPE_REGION_R3;
use cellgov_time::GuestTicks;

/// The area of the 4.93 kernel's boot SPE, from the capture
/// `lv2_logical_spe_object`.
const AREA: u64 = 0x0000_4c00_0028_0000;

/// The shadow page of the 4.93 kernel's boot SPE, from the capture
/// `lv2_logical_spe_object`.
const SHADOW: u64 = 0x0000_3000_0000_6000;

/// Doubleword 1 of the 4.93 kernel's read-only entry for a shadow page.
const fn d1(page: u64) -> u64 {
    page | PTE_M | PTE_N | PTE_PP
}

fn spe(id: u64, area: u64, shadow: u64, page: u64) -> LogicalSpe {
    LogicalSpe {
        id,
        spe_type: 1,
        vas_id: 2,
        area,
        shadow,
        shadow_real: SHADOW_STORAGE_BASE + (page << SHADOW_PAGE_SHIFT),
    }
}

fn boot() -> LogicalSpe {
    spe(11, AREA, SHADOW, 0)
}

/// A second SPE, with regions past the boot SPE's.
fn second() -> LogicalSpe {
    spe(16, AREA + 0x10_0000, SHADOW + 0x1000, 1)
}

#[test]
fn a_destroyed_spe_keeps_its_page_so_the_next_page_does_not_reuse_a_live_one() {
    let mut spes = LogicalSpeState::default();
    spes.construct(boot());
    spes.construct(second());
    assert_eq!(spes.pages_given(), 2);
    spes.destruct(boot().id);
    assert_eq!(spes.pages_given(), 2);
    assert!(spes.spe(boot().id).is_none());
    assert_eq!(spes.destroyed().get(&boot().id), Some(&boot()));
    assert_eq!(spes.spe(second().id), Some(&second()));
}

/// The shadow page that the boot call's construct gives with the state
/// `spes`.
fn constructed_shadow_real(spes: &LogicalSpeState) -> Option<u64> {
    let HypercallDisposition::Answered(answer) = construct(
        &request(),
        Some("4.93"),
        &memory(Some(5)),
        after_boot_ports(spes),
        &HeldRegions::default(),
    ) else {
        return None;
    };
    answer.changes.iter().find_map(|change| match change {
        StateChange::Spe(change) => match **change {
            SpeChange::Constructed(spe) => Some(spe.shadow_real),
            _ => None,
        },
        _ => None,
    })
}

#[test]
fn a_construct_after_a_destroy_gets_the_page_after_the_destroyed_spes_page() {
    let mut spes = LogicalSpeState::default();
    spes.construct(spe(100, AREA + 0x20_0000, SHADOW + 0x3000, 0));
    spes.destruct(100);
    assert!(spes.spes().is_empty());
    assert_eq!(
        constructed_shadow_real(&spes),
        Some(SHADOW_STORAGE_BASE + (1 << SHADOW_PAGE_SHIFT))
    );
}

#[test]
fn a_page_in_a_destroyed_spes_shadow_page_or_area_gets_the_dead_region_r3() {
    let mut spes = LogicalSpeState::default();
    spes.construct(boot());
    spes.construct(second());
    spes.destruct(boot().id);
    let writable = |address| d1(address) & !PTE_PP | 0b10;
    let cases = [
        (SHADOW, 12, d1(SHADOW)),
        (SHADOW, 12, writable(SHADOW)),
        (SHADOW, 16, d1(SHADOW)),
        (AREA, 12, d1(AREA)),
        (AREA + 0x7_F000, 12, writable(AREA + 0x7_F000)),
        (AREA, 16, d1(AREA)),
    ];
    assert_eq!(cases.len(), 6);
    for (address, shift, doubleword1) in cases {
        assert_eq!(
            region_page(&spes, address, shift, doubleword1),
            Some(SpeRegionPage::Lv1(WRITE_HTAB_DEAD_SPE_REGION_R3)),
            "{address:#x} shift {shift}"
        );
    }
    assert_eq!(WRITE_HTAB_DEAD_SPE_REGION_R3, 0x0000_0000_FFFF_FFFB);
    assert_eq!(
        region_page(&spes, second().shadow, 12, d1(second().shadow)),
        Some(SpeRegionPage::Shadow(second().shadow_real))
    );
    assert_eq!(region_page(&spes, SHADOW + 0x2000, 12, d1(SHADOW)), None);
    for address in [AREA - 0x1000, AREA + 0x8_0000] {
        assert_eq!(
            region_page(&spes, address, 12, d1(address)),
            None,
            "{address:#x}"
        );
    }
}

/// The list holds every nonzero lane of a state whose only SPE the boot
/// SPE is, destroyed.
#[test]
fn destroyed_spe_sync_term_lane_vector_golden() {
    let lane = |field, value| contribution(LaneIndex::new(196, 0, field, 0), value);
    let sum = [
        lane(0, 1),
        lane(1, 11),
        lane(2, 1),
        lane(3, 2),
        lane(4, AREA),
        lane(5, SHADOW),
        lane(6, SHADOW_STORAGE_BASE),
    ]
    .into_iter()
    .fold(0u128, u128::wrapping_add);
    let mut spes = LogicalSpeState::default();
    spes.construct(boot());
    let held = spes.sync_term();
    spes.destruct(boot().id);
    assert_eq!(spes.sync_term(), sum);
    assert_ne!(spes.sync_term(), held);
}

#[test]
fn the_hypervisors_destruct_keeps_the_boot_spe_as_destroyed() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.hold_boot_objects_below(16);
    let held = *hv.groups().spe().spes().spe(11).expect("the boot SPE");
    let r = HypercallRequest {
        unit: UnitId::new(1),
        number: DESTRUCT_LOGICAL_SPE,
        inputs: [11, 0, 0, 0, 0, 0, 0, 0],
        pc: 0x8000_0000_0003_5d98,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    };
    let HypercallDisposition::Answered(answer) = hv.dispatch(&r) else {
        panic!("54 on the boot SPE is answered");
    };
    assert_eq!(answer.r3, 0);
    let spes = hv.groups().spe().spes();
    assert_eq!(spes.destroyed().get(&11), Some(&held));
    assert_eq!(spes.pages_given(), 1);
}
