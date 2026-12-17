use super::*;
use crate::lv1::r3_marks::bit_marked;
use crate::lv1::status::LV1_ILLEGAL_PARAMETER_VALUE;

/// [OFW-4.93 lv1 a:0x2EB604-0x2EB610] `li 2; sldi 32; oris 0xffff; ori 0xffef`.
#[test]
fn a_failed_dabrx_check_returns_illegal_parameter_value_with_r4_marked() {
    assert_eq!(
        SET_DABR_DABRX_R3,
        bit_marked(2, LV1_ILLEGAL_PARAMETER_VALUE)
    );
}

/// [PPC-Book3 p:40 s:4.7] Figure 27: BTI is bit 60, and PRIVM is bits 61
/// to 63 (HYP, PNH, PRO).
#[test]
fn the_dabrx_bits_are_bti_then_hyp_pnh_and_pro_from_bit_60() {
    let bit = |n: u32| 1u64 << (63 - n);
    assert_eq!(
        [DABRX_BTI, DABRX_HYP, DABRX_PNH, DABRX_PRO],
        [bit(60), bit(61), bit(62), bit(63)]
    );
    assert_eq!(DABRX_PRIVM, 0x7);
}

/// [OFW-4.93 lv1 a:0x2EB550-0x2EB55C] `li r0, 11; and; cmpd`, then
/// [OFW-4.93 lv1 a:0x2EB560-0x2EB568] `clrldi 61; cmpdi 0`.
#[test]
fn the_handler_accepts_a_dabrx_of_bti_pnh_and_pro_with_a_privm_bit() {
    assert_eq!(SET_DABR_DABRX_ALLOWED, 11);
    let accepted: Vec<u64> = (0..=16).filter(|&dabrx| set_dabr_accepts(dabrx)).collect();
    assert_eq!(accepted, [1, 2, 3, 9, 10, 11]);
    for dabrx in [DABRX_HYP, DABRX_BTI, 0, 1 << 4, 1 << 63, u64::MAX] {
        assert!(!set_dabr_accepts(dabrx), "{dabrx:#x}");
    }
}

/// The kernel passes PRO [OFW-4.93 lv2_kernel a:0x8000000000276190]
/// [OFW-4.93 lv2_kernel a:0x8000000000276AF0], so its calls pass both
/// checks.
#[test]
fn the_kernel_dabrx_passes_both_checks() {
    assert!(set_dabr_accepts(DABRX_PRO));
}
