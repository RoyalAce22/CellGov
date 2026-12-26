//! Hypercall 66 on an enabled type 0 SPE.

use super::tests::{held, request};
use super::*;
use crate::group::spe::{id_checks, shadow_storage, EnabledSpe, InterruptMask, SpeChange};
use crate::Hypervisor;
use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::{PageSize, Region};

/// The physical SPU of each test, and the real addresses of its area and
/// its privilege 1 area.
const SPU: u64 = 3;
const AREA: u64 = 0x200_0008_0000;
const PRIVILEGE_1: u64 = 0x200_0040_2000;

/// The type 0 SPE that holds [`SPU`].
fn spe() -> u64 {
    id_checks::type_0_calls()[1].id
}

/// A hypervisor whose SPE [`spe`] holds [`SPU`], with the class 2
/// interrupt mask `mask`.
fn enabled(mask: u64) -> Hypervisor {
    let mut hv = held();
    id_checks::hold_type_0_spes(&mut hv);
    let on_spu = EnabledSpe {
        spe: spe(),
        spu: SPU,
    };
    hv.apply_change_unchecked(SpeChange::Enabled(on_spu).into());
    let mask = InterruptMask {
        spe: spe(),
        class: 2,
        mask,
    };
    hv.apply_change_unchecked(SpeChange::InterruptMaskSet(mask).into());
    hv
}

/// The interrupt status registers of the SPU, each with the word `status`,
/// and `SPU_Mbox_Stat` with `free` free inbound entries.
fn registers(status: u64, free: u8) -> Vec<Region> {
    let region = |base, size| Region::new(base, size, "registers", PageSize::Page4K);
    let mut mem = GuestMemory::from_regions(vec![
        region(AREA + 0x4_4014, 4),
        region(PRIVILEGE_1 + 0x140, 24),
    ])
    .unwrap();
    let mut write = |at, bytes: &[u8]| {
        let range = ByteRange::new(GuestAddr::new(at), bytes.len() as u64).unwrap();
        mem.apply_commit(range, bytes).unwrap();
    };
    write(AREA + 0x4_4014, &[0, 0, free, 0]);
    for class in 0..3 {
        write(PRIVILEGE_1 + 0x140 + 8 * class, &status.to_be_bytes());
    }
    mem.regions().cloned().collect()
}

fn storage(regions: Vec<Region>) -> GuestMemory {
    GuestMemory::from_regions(regions).unwrap()
}

fn write(r: &HypercallRequest, at: u64, word: u64) -> Effect {
    Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(at), 8).unwrap(),
        bytes: WritePayload::new(word.to_be_bytes().to_vec()),
        source: r.unit,
        source_time: r.tick,
    }
}

/// The class 2 status of a stopped Raw SPU before and after the console
/// cleared each bit of it, and the free inbound entries before the clear.
struct ConsoleClear {
    held: u64,
    free: u8,
    left: u64,
}

fn console_clear() -> ConsoleClear {
    let path = cellgov_micro_suite::required_capture!("spu_raw_lifecycle", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let words = payload.as_chunks::<4>().0;
    // The low word of each status, as the probe's result layout numbers it.
    let status = |word: usize| u64::from(u32::from_be_bytes(words[word]));
    let [_, _, free, _] = words[52];
    ConsoleClear {
        held: status(53),
        free,
        left: status(55),
    }
}

#[test]
fn a_clear_of_class_0_or_2_stores_the_masked_r5_and_copies_the_status_to_the_shadow_page() {
    // The class, r5, the held status and the free inbound entries; then the
    // word that the register gets [OFW-4.93 lv1 a:0x2FFC94-0x2FFCB4] and the
    // word that the shadow page gets [OFW-4.93 lv1 a:0x2FFCB8-0x2FFCCC].
    // The last row is the console's clear of each class 2 bit: the mailbox
    // threshold bit reads set straight after it, while the mailbox is empty.
    let console = console_clear();
    let rows = [
        ((0, 0, 0, 4), (0, 0)),
        ((0, 3, 0x7, 4), (3, 0x4)),
        ((0, u64::MAX, 0x7, 4), (0xFFFF_FFFE_FFFF_FFF7, 0)),
        ((2, 0, 0, 3), (0, 0)),
        ((2, 0, 0x10, 4), (0, 0x10)),
        ((2, 0x10, 0x13, 3), (0x10, 0x3)),
        (
            (2, u64::MAX, console.held, console.free),
            (u64::MAX, console.left),
        ),
    ];
    let mut hv = enabled(0);
    let before = hv.groups().clone();
    let shadow = hv
        .groups()
        .spe()
        .spes()
        .spe(spe())
        .expect("the SPE")
        .shadow_real;
    for ((class, r5, status, free), (stored, left)) in rows {
        let mut regions = registers(status, free);
        regions.push(shadow_storage());
        let r = request(spe(), class, r5);
        let mut expected = HypercallAnswer::lv1_status(0, []);
        expected.effects.extend([
            write(&r, PRIVILEGE_1 + 0x140 + 8 * class, stored),
            write(&r, shadow + 0x140 + 8 * class, left),
        ]);
        assert_eq!(expected.outputs(), Some([0; 7]));
        assert_eq!(
            hv.dispatch_with(&r, &storage(regions)),
            HypercallDisposition::Answered(expected),
            "class {class} r5 {r5:#x} status {status:#x}"
        );
    }
    assert_eq!(hv.groups(), &before);
}

#[test]
fn a_clear_whose_steps_need_a_word_or_an_interrupt_that_cellgov_lacks_is_refused() {
    let with_shadow = |mut regions: Vec<Region>| {
        regions.push(shadow_storage());
        regions
    };
    let mfc_error = "an SPE interrupt status clear that leaves an MFC error of class 0, for which lv1 copies MFC_CER, whose word no source gives";
    let interrupt = "an SPE interrupt status clear that leaves a status bit whose mask bit is set, for which the SPU sends an interrupt that CellGov does not send";
    // The class, r5 and the class 2 mask, with the storage.
    let rows = [
        (
            (0, 1, 0),
            with_shadow(registers(0x3, 4)),
            mfc_error,
        ),
        (
            (1, u64::MAX, 0),
            with_shadow(registers(0, 4)),
            "an SPE interrupt status clear of class 1 on an enabled SPE, for which lv1 copies MFC_DAR and MFC_DSIPR, whose words no source gives",
        ),
        // The empty mailbox sets the bit again.
        (
            (2, 0x10, 0x10),
            with_shadow(registers(0x10, 4)),
            interrupt,
        ),
        (
            (2, 0, 0x1),
            with_shadow(registers(0x1, 3)),
            interrupt,
        ),
        (
            (2, 0, 0),
            registers(0, 3),
            "an SPE interrupt status clear on an SPE whose shadow page CellGov holds no storage for",
        ),
        (
            (2, 0, 0),
            vec![shadow_storage()],
            "an SPE interrupt status clear on an enabled SPE whose physical SPU's registers CellGov does not hold",
        ),
    ];
    for ((class, r5, mask), regions, what) in rows {
        let r = request(spe(), class, r5);
        let d = enabled(mask).dispatch_with(&r, &storage(regions));
        assert_eq!(d, refuse(&r, what), "class {class} r5 {r5:#x}");
    }
    // The clear leaves no bit of the mask.
    let r = request(spe(), 2, 0x1);
    let regions = with_shadow(registers(0x1, 3));
    let d = enabled(0x1).dispatch_with(&r, &storage(regions));
    assert!(matches!(d, HypercallDisposition::Answered(_)), "{d:?}");
}
