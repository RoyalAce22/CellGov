//! Hypercall 66 on an enabled type 0 SPE.

use super::tests::{held, refused, request};
use super::*;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::id_checks;
use crate::group::spe::physical_spu::{
    enable_spe, registers, registers_with_messages, shadow_page, spe, storage, with_shadow, write,
    PRIVILEGE_1,
};
use crate::group::spe::{shadow_storage, InterruptMask};
use crate::Hypervisor;

/// A hypervisor whose SPE [`spe`] holds its physical SPU, with the class 2
/// interrupt mask `mask`.
fn enabled(mask: u64) -> Hypervisor {
    let mut hv = held();
    enable_spe(&mut hv);
    let mask = InterruptMask {
        spe: spe(),
        class: 2,
        mask,
    };
    hv.apply_change_unchecked(SpeChange::InterruptMaskSet(mask).into());
    hv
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
    // The class, r5, the held status, the free inbound entries, the messages
    // in the outbound interrupt mailbox and the class 2 mask. Then the word
    // that the register gets [OFW-4.93 lv1 a:0x2FFC94-0x2FFCB4] and the word
    // that the shadow page gets [OFW-4.93 lv1 a:0x2FFCB8-0x2FFCCC]. Last,
    // whether the SPU sends another interrupt [CBEA p:273 s:21.7], for which
    // lv1 copies the status again and gives the outlet an event
    // [OFW-4.93 lv1 a:0x2FFA28-0x2FFA80].
    // The last row is the console's clear of each class 2 bit: the mailbox
    // threshold bit reads set straight after it, while the mailbox is empty.
    let console = console_clear();
    let rows = [
        ((0, 0, 0, 4, 1, 0), (0, 0), false),
        ((0, 0, 0x4, 3, 0, 0x4), (0, 0x4), false),
        ((0, 3, 0x7, 4, 0, 0), (3, 0x4), false),
        (
            (0, u64::MAX, 0x7, 4, 0, 0),
            (0xFFFF_FFFE_FFFF_FFF7, 0),
            false,
        ),
        ((2, 0, 0, 3, 0, 0), (0, 0), false),
        ((2, 0, 0x3, 3, 0, 0x1), (0, 0x3), true),
        ((2, 0, 0x10, 4, 0, 0), (0, 0x10), false),
        ((2, 0x1, 0x1, 3, 0, 0x1), (0x1, 0), false),
        // [CBEA p:268 s:21.5.3] A message in the outbound interrupt mailbox holds the mailbox bit at 1.
        ((2, 0x1, 0x11, 4, 1, 0x7), (0x1, 0x11), true),
        ((2, 0x1, 0x13, 3, 0, 0), (0x1, 0x12), false),
        ((2, 0x3, 0x13, 3, 1, 0), (0x3, 0x11), false),
        ((2, 0x3, 0x13, 3, 1, 0x7), (0x3, 0x11), true),
        // [CBEA p:269 s:21.5.3] The empty inbound mailbox sets the threshold bit again after a clear.
        ((2, 0x10, 0x10, 4, 0, 0x10), (0x10, 0x10), true),
        ((2, 0x10, 0x13, 3, 0, 0), (0x10, 0x3), false),
        ((2, u64::MAX, 0x13, 4, 1, 0), (u64::MAX, 0x11), false),
        (
            (2, u64::MAX, console.held, console.free, 0, 0x7),
            (u64::MAX, console.left),
            false,
        ),
    ];
    for ((class, r5, status, free, messages, mask), (stored, left), sends) in rows {
        let mut hv = enabled(mask);
        let mut after = hv.groups().clone();
        let regions = with_shadow(registers_with_messages(class, status, free, messages));
        let r = request(spe(), class, r5);
        let mut expected = HypercallAnswer::lv1_status(0, []);
        let copy = write(&r, shadow_page(&hv) + 0x140 + 8 * class, left);
        let clear = write(&r, PRIVILEGE_1 + 0x140 + 8 * class, stored);
        expected.effects.extend([clear, copy.clone()]);
        let packet = SpeInterruptClass { spe: spe(), class };
        expected.push_change(SpeChange::InterruptRearmed(packet));
        if sends {
            expected.effects.push(copy);
            expected.push_change(SpeChange::InterruptSent(packet));
            // The outlet is on no plug, so the event only becomes pending.
            let outlet = id_checks::type_0_calls()[1].outlets[class as usize];
            expected.push_change(InterruptChange::EventPending(outlet));
        }
        for change in expected.changes.clone() {
            after.apply(change);
        }
        assert_eq!(expected.outputs(), Some([0; 7]));
        assert_eq!(
            hv.dispatch_with(&r, &storage(regions)),
            HypercallDisposition::Answered(expected),
            "class {class} r5 {r5:#x} status {status:#x} mask {mask:#x}"
        );
        assert_eq!(hv.groups(), &after);
    }
}

#[test]
fn a_clear_whose_steps_need_a_word_that_cellgov_lacks_is_refused() {
    let mfc_error = "an SPE interrupt status copy of a class 0 MFC error, for which lv1 copies MFC_CER, whose word no source gives";
    let no_registers = "an SPE interrupt status clear on an enabled SPE whose physical SPU's registers CellGov does not hold";
    // The class and r5, with the storage.
    let rows = [
        ((0, 1), with_shadow(registers(0, 0x3, 4)), mfc_error),
        (
            (1, u64::MAX),
            with_shadow(registers(1, 0, 4)),
            "an SPE interrupt status copy of class 1, for which lv1 copies MFC_DAR and MFC_DSIPR, whose words no source gives",
        ),
        (
            (2, 0),
            registers(2, 0, 3),
            "an SPE interrupt status copy to a shadow page that CellGov holds no storage for",
        ),
        // The storage lacks SPU_Mbox_Stat, the one region of 4 bytes.
        (
            (2, 0),
            with_shadow(
                registers(2, 0, 3)
                    .into_iter()
                    .filter(|region| region.size() != 4)
                    .collect(),
            ),
            no_registers,
        ),
        ((2, 0), vec![shadow_storage()], no_registers),
    ];
    for ((class, r5), regions, what) in rows {
        let r = request(spe(), class, r5);
        let d = enabled(0).dispatch_with(&r, &storage(regions));
        assert_eq!(d, refused(&r, what), "class {class} r5 {r5:#x}");
    }
    // An SPE that has the active bit without an enable call.
    let hv = enabled(0);
    let group = hv.groups().spe();
    let mut held = group.spes().spes().values();
    let type_1 = held.find(|spe| spe.spe_type == 1).expect("the type 1 SPE");
    let r = request(type_1.id, 2, 0);
    let interrupt = hv.groups().interrupt();
    let raise = RaiseState {
        bitmaps: interrupt.bitmaps(),
        ports: interrupt.ports(),
        paused: interrupt.paused(),
        storage: &storage(with_shadow(registers(2, 0, 3))),
    };
    assert_eq!(
        clear_physical_spu(&r, "4.93", &raise, type_1, 2, group),
        Err(UnmodelledError::new(
            "an SPE interrupt status clear on a running SPE that no enable call gave its physical SPU, whose clear method no read gives"
        ))
    );
}
