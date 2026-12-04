//! The liblv2 once-mutex host-handoff witness and the `module_start`
//! completeness count.

use super::super::module_start::ModuleStartCounts;
use super::{
    assert_gating_state_coherent_with_host, assert_module_start_completeness,
    LIBLV2_ONCE_MUTEX_SLOT,
};
use cellgov_core::{AddressSpaceId, Runtime};
use cellgov_time::Budget;

fn build_witness_test_rt() -> Runtime {
    // 0x103a49d8 sits inside the main region; 0x10500000 is
    // ample headroom past liblv2's load base.
    let mem = cellgov_mem::GuestMemory::from_regions(vec![cellgov_mem::Region::new(
        0,
        0x1050_0000,
        "main",
        cellgov_mem::PageSize::Page64K,
    )])
    .expect("witness test mem layout");
    Runtime::new(mem, Budget::new(1), 1)
}

fn stamp_mutex_id(rt: &mut Runtime, id: u32) {
    let range = cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(LIBLV2_ONCE_MUTEX_SLOT), 4)
        .expect("range");
    rt.place_bytes(AddressSpaceId::BOOT, range, &id.to_be_bytes())
        .expect("stamp once-mutex id");
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "lv2 host handoff witness")]
fn lv2_host_handoff_witness_fires_red_on_stale_id() {
    let mut rt = build_witness_test_rt();
    stamp_mutex_id(&mut rt, 0x4000_0005);
    assert_gating_state_coherent_with_host(&rt, true);
}

/// `(case, id stamped in the once-mutex slot, host holds that id,
/// modules loaded)`: every row is a state the witness must accept.
const WITNESS_QUIET_CASES: &[(&str, Option<u32>, bool, bool)] = &[
    ("an unstamped slot holds id zero", None, false, true),
    (
        "a stale id with no modules loaded skips the witness",
        Some(0x4000_0005),
        false,
        false,
    ),
    (
        "an id the host holds is coherent",
        Some(0x4000_0007),
        true,
        true,
    ),
];

#[test]
fn the_witness_stays_quiet_on_every_coherent_gating_state() {
    use cellgov_lv2::sync_primitives::MutexAttrs;
    assert_eq!(WITNESS_QUIET_CASES.len(), 3);
    for &(case, stamped, in_host, modules_loaded) in WITNESS_QUIET_CASES {
        let mut rt = build_witness_test_rt();
        if let Some(id) = stamped {
            if in_host {
                rt.lv2_host_mut()
                    .mutexes_mut()
                    .create_with_id(id, MutexAttrs::default())
                    .unwrap_or_else(|e| panic!("{case}: create witness mutex 0x{id:x}: {e:?}"));
            }
            stamp_mutex_id(&mut rt, id);
        }
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            assert_gating_state_coherent_with_host(&rt, modules_loaded)
        }));
        assert!(
            outcome.is_ok(),
            "{case}: witness fired for stamped {stamped:x?}, in host {in_host}, \
             modules loaded {modules_loaded}",
        );
    }
}

fn counts(total: usize, started: usize, faulted: usize, skipped: bool) -> ModuleStartCounts {
    ModuleStartCounts {
        total,
        started,
        faulted,
        skipped,
    }
}

/// `(case, total, started, faulted, skipped)`: every row is a count the
/// completeness check must accept.
const COMPLETE_CASES: &[(&str, usize, usize, usize, bool)] = &[
    (
        "a faulted start still accounts for its module",
        3,
        2,
        1,
        false,
    ),
    (
        "a boot with no modules accounts for nothing",
        0,
        0,
        0,
        false,
    ),
    (
        "a suppressed loop leaves its modules unaccounted without firing",
        3,
        0,
        0,
        true,
    ),
];

#[test]
fn every_accounted_or_suppressed_module_start_count_passes_the_completeness_check() {
    assert_eq!(COMPLETE_CASES.len(), 3);
    for &(case, total, started, faulted, skipped) in COMPLETE_CASES {
        let outcome = std::panic::catch_unwind(|| {
            assert_module_start_completeness(&counts(total, started, faulted, skipped))
        });
        assert!(
            outcome.is_ok(),
            "{case}: completeness fired for total {total}, started {started}, \
             faulted {faulted}, skipped {skipped}",
        );
    }
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "module_start: completed 1 + faulted 1 of 3 modules")]
fn a_module_that_neither_started_nor_faulted_fires_red() {
    assert_module_start_completeness(&counts(3, 1, 1, false));
}
