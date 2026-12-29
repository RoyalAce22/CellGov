//! Hypercall 30 on an irq outlet of a type 0 SPE, and the interrupts that
//! the physical SPU sends before and after it.

use super::tests::{
    enabled, held, memory, outlets, push_event, push_sent, push_shadow, refused, request, PLUG,
};
use super::*;
use crate::answer::HypercallDisposition;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::physical_spu::{registers, shadow_page, spe, write, PRIVILEGE_1};
use crate::group::spe::InterruptMask;
use crate::Hypervisor;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv1::call::{
    CLEAR_SPE_INTERRUPT_STATUS, END_OF_INTERRUPT_EXT, SET_SPE_INTERRUPT_MASK,
};

fn end(class: u64) -> HypercallRequest {
    request(END_OF_INTERRUPT_EXT, 1, 0, u64::from(PLUG) + class)
}

/// Gives the `class` of [`spe`] the mask `mask`, and its outlet a pending
/// event.
fn pend(hv: &mut Hypervisor, class: u64, mask: u64) {
    let mask = InterruptMask {
        spe: spe(),
        class,
        mask,
    };
    hv.apply_change_unchecked(SpeChange::InterruptMaskSet(mask).into());
    let pending = InterruptChange::EventPending(outlets()[class as usize]);
    hv.apply_change_unchecked(pending.into());
}

#[test]
fn an_end_of_interrupt_gives_the_outlet_an_event_while_the_status_holds_a_bit_of_the_mask() {
    // lv1 reads the status register of an SPE that holds a physical SPU, and
    // ANDs it with the kept mask [OFW-4.93 lv1 a:0x2FFB04-0x2FFB3C]. It gives
    // the event with no copy to the shadow page [OFW-4.93 lv1 a:0x2FFB74-0x2FFB80].
    // The class, the mask, the status, whether the SPE is enabled, and
    // whether the outlet gets another event.
    let rows = [
        (0, 0x7, 0x1, true, true),
        (0, 0x7, 0x8, true, false),
        (1, 0x2, 0x2, true, true),
        (2, 0, 0x10, true, false),
        (2, 0x7, 0x10, true, false),
        (2, 0x10, 0x10, false, false),
        (2, 0x10, 0x10, true, true),
        (2, 0x13, 0x12, true, true),
    ];
    for (class, mask, status, holds_spu, again) in rows {
        let mut hv = if holds_spu { enabled() } else { held() };
        pend(&mut hv, class, mask);
        let spes = hv.groups().spe().clone();
        let r = end(class);
        let mut expected = HypercallAnswer::lv1_status(0, []);
        let outlet = outlets()[class as usize];
        expected.push_change(InterruptChange::EventCleared(outlet));
        // The shadow holds no bit before the clear, so the clear only writes.
        let mut cleared = HypercallAnswer::lv1_status(0, []);
        push_shadow(&mut cleared, &r, 0);
        expected.effects.append(&mut cleared.effects);
        if again {
            push_event(&mut expected, &r, class);
        }
        let name = format!("class {class} mask {mask:#x} status {status:#x} spu {holds_spu}");
        assert_eq!(
            hv.dispatch_with(&r, &memory(registers(class, status, 4))),
            HypercallDisposition::Answered(expected),
            "{name}"
        );
        // The event is lv1's own, and the SPU sends no packet for it.
        assert_eq!(hv.groups().spe(), &spes, "{name}");
    }
}

#[test]
fn an_end_of_interrupt_needs_the_status_register_only_for_a_mask_of_an_enabled_spe() {
    let what = "an end of interrupt on an irq outlet of an enabled SPE whose physical SPU's status register CellGov does not hold";
    for (hv, mask, is_refused) in [
        (enabled(), 0x7, true),
        (enabled(), 0, false),
        (held(), 0x7, false),
    ] {
        let mut hv = hv;
        pend(&mut hv, 2, mask);
        let r = end(2);
        let d = hv.dispatch_with(&r, &memory(vec![]));
        if is_refused {
            assert_eq!(d, refused(&r, what), "mask {mask:#x}");
        } else {
            let HypercallDisposition::Answered(answer) = d else {
                panic!("mask {mask:#x}: {d:?}");
            };
            assert_eq!(answer.r3, 0, "mask {mask:#x}");
            let pending = hv.event_receive_ports().is_pending(outlets()[2]);
            assert!(!pending, "mask {mask:#x}");
        }
    }
}

#[test]
fn a_mask_sends_no_second_interrupt_before_a_store_to_the_status_register_of_its_class() {
    // [CBEA p:273 s:21.7] The SPU sends one packet of a class until software stores to the status register of the class.
    let mut storage = memory(registers(2, 0x10, 4));
    let class_0 = ByteRange::new(GuestAddr::new(PRIVILEGE_1 + 0x140), 8).unwrap();
    storage
        .apply_commit(class_0, &0x4u64.to_be_bytes())
        .unwrap();
    let mut hv = enabled();
    let shadow = shadow_page(&hv);
    let mask = |hv: &mut Hypervisor, class: u64, mask: u64| {
        let r = request(SET_SPE_INTERRUPT_MASK, spe(), class, mask);
        (r, hv.dispatch_with(&r, &storage))
    };
    let kept = |class: u64, mask: u64| {
        let mut answer = HypercallAnswer::lv1_status(0, []);
        answer.push_change(SpeChange::InterruptMaskSet(InterruptMask {
            spe: spe(),
            class,
            mask,
        }));
        answer
    };
    let answered = HypercallDisposition::Answered;
    let pending = |hv: &Hypervisor, class: usize| {
        let ports = hv.groups().interrupt().ports();
        ports.is_pending(outlets()[class])
    };

    let (_, _) = mask(&mut hv, 2, 0x10);
    assert!(pending(&hv, 2), "the first mask");
    assert_eq!(mask(&mut hv, 2, 0).1, answered(kept(2, 0)));
    hv.dispatch_with(&end(2), &storage);
    assert!(!pending(&hv, 2), "the end of interrupt");
    // The SPU sent its packet, so the mask gives no copy and no event.
    assert_eq!(mask(&mut hv, 2, 0x10).1, answered(kept(2, 0x10)));
    // The other classes keep their own packet.
    mask(&mut hv, 0, 0x4);
    assert!(pending(&hv, 0), "class 0");
    hv.dispatch_with(&end(0), &storage);
    assert!(pending(&hv, 0), "class 0 holds its status");

    // The store to the status register lets the SPU send again.
    mask(&mut hv, 2, 0);
    let clear = request(CLEAR_SPE_INTERRUPT_STATUS, spe(), 2, 0x10);
    let d = hv.dispatch_with(&clear, &storage);
    assert!(matches!(d, HypercallDisposition::Answered(_)), "{d:?}");
    assert_eq!(mask(&mut hv, 0, 0x4).1, answered(kept(0, 0x4)), "class 0");
    mask(&mut hv, 2, 0x10);
    assert!(pending(&hv, 2), "after the clear");

    // The outlet still has its event, so the next packet gives only the copy.
    mask(&mut hv, 2, 0);
    hv.dispatch_with(&clear, &storage);
    let (r, d) = mask(&mut hv, 2, 0x10);
    let mut expected = kept(2, 0x10);
    push_sent(&mut expected, 2);
    expected.effects.push(write(&r, shadow + 0x150, 0x10));
    assert_eq!(d, answered(expected));

    // The mask holds the bit that comes back, so the clear itself sends.
    let copy = write(&clear, shadow + 0x150, 0x10);
    let store = write(&clear, PRIVILEGE_1 + 0x150, 0x10);
    let mut expected = HypercallAnswer::lv1_status(0, []);
    let class = SpeInterruptClass {
        spe: spe(),
        class: 2,
    };
    expected.push_change(SpeChange::InterruptRearmed(class));
    push_sent(&mut expected, 2);
    expected.effects.extend([store, copy.clone(), copy]);
    assert_eq!(hv.dispatch_with(&clear, &storage), answered(expected));
    hv.dispatch_with(&end(2), &storage);
    assert!(pending(&hv, 2), "the status holds the bit of the mask");
    assert_eq!(mask(&mut hv, 2, 0x10).1, answered(kept(2, 0x10)));
}
