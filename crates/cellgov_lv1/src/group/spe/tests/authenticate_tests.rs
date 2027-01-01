use super::*;
use crate::group::spe::id_checks::{
    assert_non_spe_ids_get_no_entry, assert_spe_type_refused, assert_unheld_id_refused,
    hold_type_0_spes, shadow_pages, type_0_calls,
};
use crate::group::spe::{TransitionNotifier, SHADOW_STORAGE_BASE};
use crate::Hypervisor;
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv1::address_space::game_os_boot_vas_id;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_call, GameOsSpeCall};
use cellgov_time::GuestTicks;

/// An address for the parameter block, which the kernel keeps on the stack
/// of the calling thread
/// [OFW-4.93 lv2_kernel a:0x800000000005A42C-0x800000000005A474].
pub(super) const BLOCK: u64 = 0x8000_0000_00A0_1190;

/// The 4.93 kernel's boot SPE construct
/// [OFW-4.93 lv2_kernel a:0x800000000004f188], with the ids that the
/// capture `lv2_logical_spe_object` reads.
pub(super) fn boot_spe() -> &'static GameOsSpeCall {
    game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot SPE's ids")
}

/// The 4.93 kernel's call for the SPE `spe_id`
/// [OFW-4.93 lv2_kernel a:0x800000000004EECC-0x800000000004EED8]. r5 to
/// r10 hold values that lv1 does not read.
pub(super) fn request(spe_id: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: AUTHENTICATE_PROGRAM_SEGMENT,
        inputs: [spe_id, BLOCK, 2, 3, 4, 5, 6, u64::MAX],
        pc: 0x8000_0000_0004_eed8,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(63_190),
        time_base: 0,
    }
}

/// A hypervisor at 4.93 that holds the boot SPE with its outlets, each
/// boot object below them, and the kernel's six type 0 SPEs.
pub(super) fn held() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let top = boot_spe().outlets.into_iter().max().expect("an outlet");
    hv.hold_boot_objects_below(boot_spe().id.max(top) + 1);
    hold_type_0_spes(&mut hv);
    hv
}

/// lv1's write of `bytes` at `offset` of the boot SPE's shadow page.
fn shadow_write(r: &HypercallRequest, offset: u64, bytes: &[u8]) -> Effect {
    let address = GuestAddr::new(SHADOW_STORAGE_BASE + offset);
    Effect::SharedWriteIntent {
        range: ByteRange::new(address, bytes.len() as u64).expect("a range"),
        bytes: WritePayload::new(bytes.to_vec()),
        source: r.unit,
        source_time: r.tick,
    }
}

#[test]
fn the_kernels_call_starts_the_type_1_spe_and_resets_its_completion_words() {
    // The kernel gave the classes the masks 7, 3 and 7, and the notifier
    // the mask 1 [OFW-4.93 lv2_kernel a:0x800000000004F228-0x800000000004F238].
    let id = boot_spe().id;
    let mut hv = held();
    for (class, mask) in [(0, 7), (1, 3), (2, 7)] {
        let mask = InterruptMask {
            spe: id,
            class,
            mask,
        };
        hv.apply_change_unchecked(SpeChange::InterruptMaskSet(mask).into());
    }
    let notifier = TransitionNotifier {
        spe: id,
        port: 16,
        mask: 1,
    };
    hv.apply_change_unchecked(SpeChange::NotifierSet(notifier).into());
    let r = request(id);
    let HypercallDisposition::Answered(answer) = hv.dispatch_with(&r, &shadow_pages()) else {
        panic!("{:?}", hv.refusal());
    };
    assert_eq!((answer.r3, answer.outputs()), (0, Some([0; 7])));
    let program = crate::answer::unmodelled("the program that the SPE runs");
    assert_eq!(answer.assumed, Some(program));
    // The status 3 follows the running flags [OFW-4.93 lv1 a:0x2F9780-0x2F97D8].
    // The start then zeroes the eight copies of the interrupt registers
    // [OFW-4.93 lv1 a:0x2FC138-0x2FC17C], and then +0xF10, +0xF18 and +0x30
    // [OFW-4.93 lv1 a:0x319C58-0x319C68].
    let mut writes = vec![shadow_write(&r, 0xF00, &3u64.to_be_bytes())];
    for offset in [0x610, 0x620, 0x800, 0x810, 0xC00, 0x140, 0x148, 0x150] {
        writes.push(shadow_write(&r, offset, &[0; 8]));
    }
    writes.push(shadow_write(&r, 0xF10, &[0; 8]));
    writes.push(shadow_write(&r, 0xF18, &[0; 4]));
    writes.push(shadow_write(&r, 0x30, &[0; 4]));
    assert_eq!(answer.effects, writes);
    let spe = hv.groups().spe();
    let running = SpeRequest {
        spe: id,
        block: BLOCK,
    };
    assert_eq!(
        spe.enabled().requests().requests(),
        &BTreeMap::from([(id, running)])
    );
    // The start gives the classes the masks 0, 3 and 3
    // [OFW-4.93 lv1 a:0x329AE0-0x329AF4].
    let masks: Vec<_> = spe.masks().masks().values().copied().collect();
    let mask = |class| InterruptMask {
        spe: id,
        class,
        mask: 3,
    };
    assert_eq!(masks, [mask(1), mask(2)]);
    assert_eq!(spe.notifiers().notifiers()[&id], notifier);
}

#[test]
fn an_id_of_no_type_1_spe_gets_no_entry_and_an_unknown_id_or_type_is_refused() {
    // [OFW-4.93 lv1 a:0x31C344-0x31C360] [OFW-4.93 lv1 a:0x31C3F8-0x31C408]
    let mut hv = held();
    let before = hv.clone();
    let type_0 = type_0_calls()[0].id;
    assert_eq!(hv.dispatch(&request(type_0)), status(0x1_FFFF_FFFA));
    assert_eq!(hv, before);
    assert_non_spe_ids_get_no_entry(held, request, true);
    assert_unheld_id_refused(
        held,
        request,
        "an SPE segment request whose spe id names no object CellGov holds",
    );
    assert_spe_type_refused(
        held,
        request,
        3,
        "an SPE segment request on an SPE whose type's +192 doubleword no read gives",
    );
}

#[test]
fn a_start_that_cellgov_cannot_answer_is_refused_and_starts_nothing() {
    const EVENT: &str = "an SPE segment request on an SPE whose transition notifier takes an event of the start, which CellGov does not send";
    let notified = |mask| {
        let mut hv = held();
        let notifier = TransitionNotifier {
            spe: boot_spe().id,
            port: 16,
            mask,
        };
        hv.apply_change_unchecked(SpeChange::NotifierSet(notifier).into());
        hv
    };
    let mut no_type_1 = Hypervisor::new();
    no_type_1.set_firmware("4.93");
    no_type_1.hold_boot_address_space();
    let vas_id = game_os_boot_vas_id("4.93").expect("the boot vas id");
    let id = boot_spe().id;
    let rows = [
        // lv1 sends 2 as it queues the SPE, and 4 as it starts the SPE.
        (notified(2), id, shadow_pages(), EVENT),
        (notified(4), id, shadow_pages(), EVENT),
        (
            held(),
            id,
            GuestMemory::new(0),
            "an SPE whose shadow page's status doubleword CellGov holds no storage for",
        ),
        (
            no_type_1,
            vas_id,
            shadow_pages(),
            "an SPE segment request on an object other than a type 1 SPE before any type 1 construct answer, so the worker's flag check is not known to pass",
        ),
    ];
    for (mut hv, id, storage, what) in rows {
        let r = request(id);
        let before = hv.groups().clone();
        assert_eq!(hv.dispatch_with(&r, &storage), refuse(&r, what), "{what}");
        assert_eq!(hv.groups(), &before, "{what}");
    }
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
    let r = request(boot_spe().id);
    for firmware in [None, Some("4.92"), Some("3.55")] {
        assert_eq!(
            authenticate(&r, firmware, &table, groups.spe(), &shadow_pages()),
            refuse(
                &r,
                "an SPE segment request at a firmware whose lv1 handler is not read"
            ),
            "{firmware:?}"
        );
    }
}
