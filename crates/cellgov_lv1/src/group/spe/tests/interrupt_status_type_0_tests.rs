//! Hypercall 67 on an SPE whose doubleword at +184 has the active bit.

use super::tests::{boot_spe, held, refused, request};
use super::*;
use crate::group::spe::id_checks::type_0_calls;
use crate::group::spe::physical_spu::{
    enable_spe, registers, set_cause, shadow_page, spe, storage, with_shadow, FaultCopies,
};
use crate::group::spe::shadow_storage;
use crate::Hypervisor;

/// A hypervisor whose SPE [`spe`] holds its physical SPU.
fn enabled() -> Hypervisor {
    let mut hv = held();
    enable_spe(&mut hv);
    hv
}

#[test]
fn an_enabled_spe_answers_the_masked_status_and_copies_the_whole_status_to_the_shadow_page() {
    const CAUSE: u64 = 0x4000_0000;
    let none = FaultCopies::default();
    let copies = |cause, unsourced| FaultCopies { cause, unsourced };
    let error = copies(None, &[0xC00]);
    let compare = copies(None, &[0x800, 0x620, 0x810]);
    // The class and the word of its register; then r4, which is the word
    // under the class mask [OFW-4.93 lv1 a:0x2FA4B4-0x2FA4C0]. The shadow
    // page gets the word before the AND [OFW-4.93 lv1 a:0x2FFD84-0x2FFD8C].
    // Last, the fault registers that lv1 copies with it
    // [OFW-4.93 lv1 a:0x2FC180-0x2FC24C].
    let rows = [
        (0, 0, 0, none),
        (0, 0x1, 0x1, error),
        (0, 0x2, 0x2, error),
        (0, 0x4, 0x4, none),
        (0, 0xFFFF_FFFF_FFFF_FFFC, 0xFFFF_FFFE_FFFF_FFF4, none),
        (1, 0, 0, FaultCopies::CLASS_1),
        (1, 0x1, 0x1, FaultCopies::CLASS_1),
        (1, 0x2, 0x2, copies(Some(CAUSE), &[0x800, 0x620])),
        (1, 0x4, 0x4, compare),
        (1, 0x8, 0x8, compare),
        (
            1,
            u64::MAX,
            u64::MAX,
            copies(Some(CAUSE), compare.unsourced),
        ),
        (2, 0, 0, none),
        (2, 0x13, 0x13, none),
        (2, u64::MAX, u64::MAX, none),
    ];
    let mut hv = enabled();
    let before = hv.groups().clone();
    let shadow = shadow_page(&hv);
    for (class, status, r4, copies) in rows {
        let mut storage = storage(with_shadow(registers(class, status, 4)));
        set_cause(&mut storage, CAUSE);
        let r = request(spe(), class);
        let mut expected = HypercallAnswer::lv1_status(0, [r4]);
        copies.push(&mut expected, &r, shadow, (class, status));
        assert_eq!(expected.outputs(), Some([r4, 0, 0, 0, 0, 0, 0]));
        assert_eq!(
            hv.dispatch_with(&r, &storage),
            HypercallDisposition::Answered(expected),
            "class {class} status {status:#x}"
        );
        // A type 0 SPE that no call enabled reads no register.
        assert_eq!(
            hv.dispatch_with(&request(type_0_calls()[0].id, class), &storage),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(0, [0])),
            "class {class} status {status:#x}"
        );
    }
    assert_eq!(hv.groups(), &before);
}

#[test]
fn a_status_whose_copy_or_register_cellgov_lacks_is_refused() {
    let no_page = "an SPE interrupt status copy to a shadow page that CellGov holds no storage for";
    let rows = [
        (1, registers(1, 0, 4), no_page),
        (1, registers(1, 0x2, 4), no_page),
        (2, registers(2, 0x10, 4), no_page),
        (
            2,
            vec![shadow_storage()],
            "an SPE interrupt status call on an enabled SPE whose physical SPU's registers CellGov does not hold",
        ),
    ];
    for (class, regions, what) in rows {
        let r = request(spe(), class);
        let d = enabled().dispatch_with(&r, &storage(regions));
        assert_eq!(d, refused(&r, what), "class {class}");
    }
}

#[test]
fn a_running_spe_that_no_enable_call_gave_an_spu_is_refused() {
    let hv = enabled();
    let group = hv.groups().spe();
    let type_1 = group.spes().spe(boot_spe().id).expect("the type 1 SPE");
    let storage = storage(with_shadow(registers(2, 0x10, 4)));
    let r = request(type_1.id, 2);
    assert_eq!(
        physical_status(&r, "4.93", &storage, type_1, 2, group),
        Err(UnmodelledError::new(
            "an SPE interrupt status call on a running SPE that no enable call gave its physical SPU, whose status method no read gives"
        ))
    );
}
