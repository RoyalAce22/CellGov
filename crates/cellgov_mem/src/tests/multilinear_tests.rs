//! The shared Multilinear-128 arithmetic against hand-computed sums.

use super::*;

#[test]
fn accumulate_adds_the_additive_key_and_each_key_times_its_lane() {
    let keys = [1u128 << 64, 1 << 64, 2 << 64];
    assert_eq!(multilinear_accumulate(&keys, &[3, 5]), 14 << 64);
    assert_eq!(multilinear_hash(&keys, &[3, 5]), 14);
}

#[test]
fn accumulate_wraps_modulo_2_pow_128() {
    assert_eq!(multilinear_accumulate(&[1, u128::MAX], &[1]), 0);
    assert_eq!(multilinear_accumulate(&[0, 1 << 127], &[2]), 0);
}

#[test]
fn finish_is_the_high_half_of_the_accumulator() {
    assert_eq!(
        multilinear_finish(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210),
        0x0123_4567_89ab_cdef
    );
}

#[test]
fn lane_delta_is_the_accumulator_change_in_both_directions() {
    let keys: [u128; 4] = core::array::from_fn(|k| indexed_key(7, k as u64));
    let base = [0x8000_0000_0000_0000, 3, u64::MAX];
    let acc = multilinear_accumulate(&keys, &base);
    for lane in 0..base.len() {
        for new in [0, 1, u64::MAX, base[lane] ^ (1 << 63)] {
            let mut moved = base;
            moved[lane] = new;
            assert_eq!(
                acc.wrapping_add(multilinear_lane_delta(keys[lane + 1], base[lane], new)),
                multilinear_accumulate(&keys, &moved),
                "lane {lane} -> {new:#x}"
            );
        }
    }
}
