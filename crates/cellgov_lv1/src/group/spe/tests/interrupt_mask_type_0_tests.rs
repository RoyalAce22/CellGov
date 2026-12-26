use super::tests::{kept, request};
use super::*;
use crate::group::spe::id_checks::{hold_type_0_spes, type_0_calls};
use crate::group::spe::physical_spu;
use crate::Hypervisor;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv1::call::{DESTRUCT_LOGICAL_SPE, ENABLE_LOGICAL_SPE};

/// A hypervisor at 4.93 that holds the six type 0 SPEs of the kernel's
/// boot, none enabled.
fn with_type_0_spes() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hold_type_0_spes(&mut hv);
    hv
}

/// Sends `number` with the spe id `spe` in r3 and `r4` in r4, and requires
/// success.
fn succeed(hv: &mut Hypervisor, number: u64, spe: u64, r4: u64) {
    let mut r = request(spe, r4, 0);
    r.number = number;
    let regions = physical_spu::registers(0, 0, 3);
    let storage = physical_spu::storage(physical_spu::with_shadow(regions));
    let d = hv.dispatch_with(&r, &storage);
    assert!(
        matches!(
            d,
            HypercallDisposition::Answered(HypercallAnswer { r3: 0, .. })
        ),
        "hypercall {number}: {d:?}"
    );
}

/// Each mask that `hv` keeps, as the spe id, the class and the mask.
fn masks(hv: &Hypervisor) -> Vec<(u64, u64, u64)> {
    let masks = hv.groups().spe().masks().masks().values();
    masks.map(|m| (m.spe, m.class, m.mask)).collect()
}

#[test]
fn a_type_0_spe_keeps_the_class_bits_of_each_mask_before_and_after_its_enable() {
    // The type 0 mask method stores the mask and returns 0 with a physical
    // SPU and without one [OFW-4.93 lv1 a:0x2FFBE0-0x2FFC2C]. lv1 ANDs r5
    // with 0xFFFFFFFE_FFFFFFF7 for class 0
    // [OFW-4.93 lv1 a:0x2FA24C-0x2FA25C] [OFW-4.93 lv1 a:0x329A98-0x329AAC].
    let calls = [
        (0, 7, 7),
        (0, u64::MAX, 0xFFFF_FFFE_FFFF_FFF7),
        (1, 3, 3),
        (2, u64::MAX, u64::MAX),
        (2, 0, 0),
    ];
    // Each class of the SPU has the status 0.
    let [id, spu] = [physical_spu::spe(), 3];
    let regions = physical_spu::registers(0, 0, 3);
    let mut storage = physical_spu::storage(physical_spu::with_shadow(regions));
    for class in 0..3 {
        let register = GuestAddr::new(physical_spu::PRIVILEGE_1 + 0x140 + 8 * class);
        let range = ByteRange::new(register, 8).expect("the register");
        storage.apply_commit(range, &[0; 8]).expect("the status");
    }
    for enabled in [false, true] {
        let mut hv = with_type_0_spes();
        if enabled {
            succeed(&mut hv, ENABLE_LOGICAL_SPE, id, spu);
        }
        for (class, mask, held) in calls {
            assert_eq!(
                hv.dispatch_with(&request(id, class, mask), &storage),
                kept(id, class, held),
                "enabled {enabled}, class {class}, mask {mask:#x}"
            );
        }
        assert_eq!(
            masks(&hv),
            [(id, 0, 0xFFFF_FFFE_FFFF_FFF7), (id, 1, 3)],
            "enabled {enabled}"
        );
    }
}

#[test]
fn an_enable_keeps_the_masks_and_a_destruct_removes_only_those_of_its_spe() {
    // The enable method stores the kept mask in the SPU's register and
    // leaves +112 of the interrupt object alone
    // [OFW-4.93 lv1 a:0x2FFEE8-0x2FFF10].
    let mut hv = with_type_0_spes();
    let calls = type_0_calls();
    let (first, second) = (calls[0].id, calls[1].id);
    assert_eq!(hv.dispatch(&request(first, 1, 3)), kept(first, 1, 3));
    assert_eq!(hv.dispatch(&request(second, 2, 7)), kept(second, 2, 7));
    succeed(&mut hv, ENABLE_LOGICAL_SPE, first, 3);
    assert_eq!(masks(&hv), [(first, 1, 3), (second, 2, 7)]);
    succeed(&mut hv, DESTRUCT_LOGICAL_SPE, first, 0);
    assert_eq!(masks(&hv), [(second, 2, 7)]);
}
