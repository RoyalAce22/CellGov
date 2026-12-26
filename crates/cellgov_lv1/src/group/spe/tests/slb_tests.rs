use super::*;
use crate::group::spe::id_checks::{
    assert_non_spe_ids_get_no_entry, assert_spe_type_refused, assert_unheld_id_refused,
    hold_type_0_spes, rebuild_boot_spe, type_0_calls,
};
use crate::group::spe::{EnabledSpe, SpeRequest};
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_call, GameOsSpeCall};
use cellgov_time::GuestTicks;

/// The 4.93 kernel's boot SPE construct
/// [OFW-4.93 lv2_kernel a:0x800000000004f188], with the ids that the
/// capture `lv2_logical_spe_object` reads.
fn boot_spe() -> &'static GameOsSpeCall {
    game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot SPE's ids")
}

/// A call with r3 to r7 in `inputs`, at the `sc` of the 4.93 kernel's
/// write [OFW-4.93 lv2_kernel a:0x8000000000034D08-0x8000000000034D2C].
fn request(inputs: [u64; 5]) -> HypercallRequest {
    let [r3, r4, r5, r6, r7] = inputs;
    HypercallRequest {
        unit: UnitId::new(1),
        number: SET_SLB_FOR_LOGICAL_SPU,
        inputs: [r3, r4, r5, r6, r7, 0, 0, 0],
        pc: 0x8000_0000_0003_4d2c,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(63_190),
        time_base: 0,
    }
}

/// A hypervisor at 4.93 that holds the boot SPE with its outlets, each
/// boot object below them, and the kernel's six type 0 SPEs.
fn held() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let top = boot_spe().outlets.into_iter().max().expect("an outlet");
    hv.hold_boot_objects_below(boot_spe().id.max(top) + 1);
    hold_type_0_spes(&mut hv);
    hv
}

/// The entries of two SPEs other than the boot SPE, with a lower and a
/// higher spe id.
///
/// Each entry has an index that the boot SPE's calls use too.
fn other_entries() -> [SpeSlbEntry; 2] {
    [boot_spe().id - 1, boot_spe().id + 100].map(|spe| SpeSlbEntry {
        spe,
        index: 0,
        esid: 5,
        vsid: 6,
    })
}

/// The index, ESID doubleword and VSID doubleword of each entry that `hv`
/// keeps for the boot SPE. Asserts that `hv` keeps [`other_entries`] beside
/// them, and no other entry.
fn kept(hv: &Hypervisor) -> Vec<(u64, u64, u64)> {
    let entries = hv.groups().spe().slb().entries().values();
    let (boot, others): (Vec<&SpeSlbEntry>, Vec<&SpeSlbEntry>) =
        entries.partition(|entry| entry.spe == boot_spe().id);
    assert_eq!(others, other_entries().iter().collect::<Vec<_>>());
    boot.into_iter()
        .map(|entry| (entry.index, entry.esid, entry.vsid))
        .collect()
}

#[test]
fn each_operation_changes_the_entries_that_lv1_changes_and_returns_0() {
    // Entries 0 and 2 have the same ESID and different class bits. Entry 7 is
    // not valid, and holds reserved ESID bits, which lv1 stores unmasked.
    // lv1's method: [OFW-4.93 lv1 a:0x2FA0A0-0x2FA238].
    let first = (0, 0x3800_0000, 0x1230_0000_0400);
    let other_class = (2, 0x3800_0000, 0x1230_0000_0480);
    let not_valid = (7, 0x9_4000_0005, 0x0045_6000_0000);
    let rows = [
        ("write 0", [0, 0, first.1, first.2], vec![first]),
        (
            "write 2",
            [0, 2, other_class.1, other_class.2],
            vec![first, other_class],
        ),
        (
            "write 7",
            [0, 7, not_valid.1, not_valid.2],
            vec![first, other_class, not_valid],
        ),
        (
            "invalidate an ESID that no entry holds",
            [3, 0, 0x4000_0000, 0],
            vec![first, other_class, not_valid],
        ),
        (
            "invalidate an ESID that only the other SPEs' entries have",
            [3, 0, 0, 0],
            vec![first, other_class, not_valid],
        ),
        (
            "invalidate with the class bit, and other low bits of r6",
            [3, 0, 0x3FFF_FFFF, u64::MAX],
            vec![first, not_valid],
        ),
        (
            "invalidate an entry that is not valid",
            [3, 0, 0x9_4000_0000, 0],
            vec![first],
        ),
        (
            "write 0 again",
            [0, 0, not_valid.1, not_valid.2],
            vec![(0, not_valid.1, not_valid.2)],
        ),
        (
            "write 1",
            [0, 1, first.1, first.2],
            vec![(0, not_valid.1, not_valid.2), (1, first.1, first.2)],
        ),
        (
            "clear 0, with r6 and r7 not read",
            [1, 0, 1, 1],
            vec![(1, first.1, first.2)],
        ),
        (
            "write 5",
            [0, 5, 0, 1],
            vec![(1, first.1, first.2), (5, 0, 1)],
        ),
        (
            "write 0 with a VSID doubleword of 0",
            [0, 0, 0x5000_0000, 0],
            vec![(0, 0x5000_0000, 0), (1, first.1, first.2), (5, 0, 1)],
        ),
        (
            "invalidate with each low bit of r6 but the class bit",
            [3, 0, 0x37FF_FFFF, 0],
            vec![(0, 0x5000_0000, 0), (5, 0, 1)],
        ),
        ("invalidate all", [2, 0, 0, 0], vec![]),
    ];
    // For an SPE that runs a request, the method also writes the registers of
    // the physical SPU, and its record and r3 are the same.
    for (spe, spe_type, runs) in [
        ("type 1", 1, false),
        ("running type 1", 1, true),
        ("type 2", 2, false),
    ] {
        let mut hv = held();
        rebuild_boot_spe(&mut hv, spe_type);
        if runs {
            let started = SpeRequest {
                spe: boot_spe().id,
                block: 0,
            };
            hv.apply_change_unchecked(SpeChange::RequestStarted(started).into());
        }
        let requests = hv.groups().spe().enabled().requests().requests();
        assert_eq!(requests.contains_key(&boot_spe().id), runs, "{spe}");
        for entry in other_entries() {
            hv.apply_change_unchecked(SpeChange::SlbEntrySet(entry).into());
        }
        let before = hv.clone();
        for (row, [r4, r5, r6, r7], entries) in &rows {
            let d = hv.dispatch(&request([boot_spe().id, *r4, *r5, *r6, *r7]));
            let HypercallDisposition::Answered(answer) = &d else {
                panic!("{spe}, {row}: {d:?}");
            };
            assert_eq!(answer.r3, 0, "{spe}, {row}");
            assert_eq!(answer.outputs(), Some([0; 7]), "{spe}, {row}");
            assert!(answer.effects.is_empty(), "{spe}, {row}");
            assert_eq!(&kept(&hv), entries, "{spe}, {row}");
        }
        assert_eq!(hv, before, "{spe}");
    }
}

#[test]
fn a_failed_check_gives_its_status_in_lv1_order_and_keeps_the_state() {
    // lv1 makes the operation check, the index check and the lookup in this
    // order [OFW-4.93 lv1 a:0x31AD90-0x31AD9C]
    // [OFW-4.93 lv1 a:0x31AEBC-0x31AEC8].
    let mut hv = held();
    let type_0 = type_0_calls();
    let enabled = EnabledSpe {
        spe: type_0[1].id,
        spu: 1,
    };
    hv.apply_change_unchecked(SpeChange::Enabled(enabled).into());
    let (spe, no_id) = (boot_spe().id, u64::MAX);
    let (operation, index, no_entry) = (0x2_FFFF_FFEF, 0x4_FFFF_FFF1, 0x1_FFFF_FFFA);
    let rows = [
        ([spe, 4, 0], operation),
        ([spe, 1 << 32, 0], operation),
        ([no_id, u64::MAX, 8], operation),
        ([spe, 0, 8], index),
        ([spe, 2, 1 << 32], index),
        ([no_id, 3, u64::MAX], index),
        ([type_0[0].id, 0, 0], no_entry),
        ([type_0[0].id, 2, 0], no_entry),
        ([type_0[1].id, 3, 7], no_entry),
    ];
    let before = hv.clone();
    for ([r3, r4, r5], r3_out) in rows {
        assert_eq!(
            hv.dispatch(&request([r3, r4, r5, 0x3800_0000, 0x400])),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3_out, [])),
            "id {r3} operation {r4:#x} index {r5:#x}"
        );
        assert_eq!(hv, before, "id {r3} operation {r4:#x} index {r5:#x}");
    }
}

#[test]
fn an_id_of_no_spe_and_an_spe_of_an_unread_type_get_the_answers_of_the_id_checks() {
    let write = |id| request([id, 0, 0, 0x3800_0000, 0x400]);
    assert_non_spe_ids_get_no_entry(held, write, true);
    assert_unheld_id_refused(
        held,
        write,
        "an SPE SLB call whose spe id names no object CellGov holds",
    );
    assert_spe_type_refused(
        held,
        write,
        3,
        "an SPE SLB call on an SPE of a type with no lv1 worker",
    );
}

#[test]
fn a_firmware_whose_handler_is_not_read_is_refused() {
    let hv = held();
    let groups = hv.groups();
    let table = ObjectTable {
        ports: groups.interrupt().ports(),
        spes: groups.spe().spes(),
        spaces: groups.memory().spaces(),
    };
    for r in [
        request([boot_spe().id, 0, 0, 0, 0]),
        request([boot_spe().id, 4, 0, 0, 0]),
    ] {
        for firmware in [None, Some("4.92"), Some("3.55")] {
            assert_eq!(
                set_slb(&r, firmware, &table, groups.spe().slb()),
                refuse(
                    &r,
                    "an SPE SLB call at a firmware whose lv1 handler is not read"
                ),
                "{firmware:?} operation {}",
                r.r(4)
            );
        }
    }
}
