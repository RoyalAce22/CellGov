//! Hypercall 66 on the data storage bit of class 1 of an enabled type 0
//! SPE, with the cause in r6.

use super::tests::{held, refused, request};
use super::*;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::physical_spu::{
    enable_spe, registers, set_cause, shadow_page, spe, storage, with_shadow, write, FaultCopies,
    PRIVILEGE_1,
};
use crate::group::spe::{id_checks, InterruptMask};
use crate::Hypervisor;

/// A hypervisor whose SPE [`spe`] holds its physical SPU, with the class 1
/// interrupt mask `mask`.
fn enabled(mask: u64) -> Hypervisor {
    let mut hv = held();
    enable_spe(&mut hv);
    let mask = InterruptMask {
        spe: spe(),
        class: 1,
        mask,
    };
    hv.apply_change_unchecked(SpeChange::InterruptMaskSet(mask).into());
    hv
}

#[test]
fn a_clear_of_the_data_storage_bit_first_stores_r6_as_the_cause_that_can_hold_the_bit() {
    // r5, r6, the held cause and status, and the mask. Then the cause that
    // lv1 stores [OFW-4.93 lv1 a:0x2FA32C-0x2FA354], the status that is left
    // [CBEA p:266 s:21.5.2], and whether the SPU sends another interrupt
    // [CBEA p:273 s:21.7].
    let rows = [
        ((0x1, u64::MAX, 0x4000_0000, 0x3, 0), None, 0x2, false),
        ((0x1, u64::MAX, 0x4000_0000, 0x3, 0x2), None, 0x2, true),
        ((0x2, 0, 0, 0x3, 0), Some(0), 0x1, false),
        ((0x2, 0, 0x4000_0000, 0x2, 0x2), Some(0), 0, false),
        ((0x2, 0, 0x4000_0000, 0x3, 0x3), Some(0), 0x1, true),
        (
            (0x2, 0x0800_0000, 0x4000_0000, 0x2, 0x2),
            Some(0x0800_0000),
            0x2,
            true,
        ),
        ((0x3, u64::MAX, 0, 0x1, 0), Some(0x4E40_0000), 0x2, false),
    ];
    for ((r5, r6, before, status, mask), cause, left, sends) in rows {
        let mut hv = enabled(mask);
        let mut storage = storage(with_shadow(registers(1, status, 4)));
        set_cause(&mut storage, before);
        let mut r = request(spe(), 1, r5);
        r.inputs[3] = r6;
        let shadow = shadow_page(&hv);
        let mut expected = HypercallAnswer::lv1_status(0, []);
        if let Some(cause) = cause {
            let copy = write(&r, shadow + 0x610, cause);
            let register = write(&r, PRIVILEGE_1 + 0x610, cause);
            expected.effects.extend([copy, register]);
        }
        expected.effects.push(write(&r, PRIVILEGE_1 + 0x148, r5));
        let copies = FaultCopies {
            cause: (left & 0x2 != 0).then_some(cause.unwrap_or(before)),
            ..FaultCopies::CLASS_1
        };
        copies.push(&mut expected, &r, shadow, (1, left));
        let packet = SpeInterruptClass {
            spe: spe(),
            class: 1,
        };
        expected.push_change(SpeChange::InterruptRearmed(packet));
        if sends {
            copies.push(&mut expected, &r, shadow, (1, left));
            expected.push_change(SpeChange::InterruptSent(packet));
            let outlet = id_checks::type_0_calls()[1].outlets[1];
            expected.push_change(InterruptChange::EventPending(outlet));
        }
        assert_eq!(
            hv.dispatch_with(&r, &storage),
            HypercallDisposition::Answered(expected),
            "r5 {r5:#x} r6 {r6:#x} cause {before:#x} status {status:#x} mask {mask:#x}"
        );
    }
    let r = request(spe(), 1, 0x2);
    let no_page = "an SPE interrupt status copy to a shadow page that CellGov holds no storage for";
    let no_registers = "an SPE interrupt status clear on an enabled SPE whose physical SPU's registers CellGov does not hold";
    let mut no_cause = registers(1, 0x2, 4);
    no_cause.retain(|region| region.base() != PRIVILEGE_1 + 0x610);
    let refusals = [
        (registers(1, 0x2, 4), no_page),
        (with_shadow(no_cause.clone()), no_registers),
        (no_cause, no_registers),
    ];
    for (regions, what) in refusals {
        let d = enabled(0).dispatch_with(&r, &storage(regions));
        assert_eq!(d, refused(&r, what));
    }
}
