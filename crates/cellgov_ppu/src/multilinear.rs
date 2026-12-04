//! Multilinear-128: a strongly universal hash over the PPU register-file lanes.
//!
//! The hash reads a state as [`LANE_COUNT`] integer lanes, each 64 bits:
//!
//! | Lanes     | Field                                                                            |
//! | ---       | ---                                                                              |
//! | 0..=31    | `gpr[0..32]`                                                                     |
//! | 32        | `lr`                                                                             |
//! | 33        | `ctr`                                                                            |
//! | 34        | `xer`                                                                            |
//! | 35        | `cr`, zero-extended                                                              |
//! | 36        | reservation tag: 0 for none, 1 for a held line                                   |
//! | 37        | reservation line address, 0 for none                                             |
//! | 38        | `fpscr`, zero-extended                                                           |
//! | 39        | `vrsave`, zero-extended                                                          |
//! | 40..=71   | `fpr[0..32]`, raw bit patterns                                                   |
//! | 72..=135  | `vr[k]`: lane `72 + 2k` is bits 0:63 (the high half), lane `73 + 2k` bits 64:127 |
//! | 136       | `vscr`, zero-extended                                                            |
//! | 137       | the supervisor registers' digest ([`supervisor_lane`]), else the unit-use bits   |
//!
//! It then computes
//!
//! ```text
//! acc  = KEYS[0] + sum over i of KEYS[i + 1] * lane[i]      (mod 2^128)
//! hash = acc >> 64
//! ```
//!
//! # Collision bound
//!
//! [LemireKaser2014 p:4 s:3] Theorem 3.1 with K = 128 and L = 64: over a
//! uniform draw of the keys, the family `acc >> 63` is strongly universal
//! over fixed-length lane vectors, with K - L + 1 = 65 output bits.
//!
//! [LemireKaser2014 p:2 s:1] Strong universality over a set of output
//! bits holds over each subset of those bits, so `acc >> 64` keeps it.
//!
//! Thus two distinct lane vectors give the same hash with a probability
//! of at most 2^-64. Over N compared pairs the union bound gives
//! N * 2^-64.
//!
//! The bound holds only while the first and the last of these conditions
//! stay true. The middle one is a check on the committed keys:
//!
//! - The lane encoding is fixed-length and injective, except for the
//!   supervisor lane. The reservation takes two lanes, so no reservation
//!   and a reservation of line 0 give different vectors. The supervisor
//!   lane holds a Multilinear-128 hash of the supervisor block under its
//!   own keys. Two distinct blocks give the same lane with a probability
//!   of at most 2^-64, so the bound for a pair of states is 2^-63.
//! - The keys are distinct and nonzero. [LemireKaser2014 p:4 s:3] The
//!   theorem draws each key uniformly and does not need this; the check
//!   rejects a fixed key that ignores a lane or makes two lanes
//!   interchangeable. The tests also check that for each pair of
//!   multiplier keys, the sum and the difference are nonzero modulo
//!   2^65. This excludes, for these keys, the case where two lanes that
//!   each change in bit 63 cancel.
//! - No state that the runtime produces depends on the keys. The keys
//!   are fixed, and the bound is over the key draw. A fixed key keeps the
//!   bound while nothing that picks the input knows the key
//!   [CarterWegman1979 p:147 s:Properties of Universal Classes]. So a
//!   hash value must not steer which states the runtime produces.
//!
//! # Why the accumulator is 128 bits
//!
//! With a 64-bit accumulator and 64-bit keys, the theorem covers one
//! output bit. Two registers that each change in bit 63 change the sum
//! by `(k_a + k_b) * 2^63`, which is 0 modulo 2^64 when `k_a` and `k_b`
//! have the same parity. [`accumulate_with`] adds the terms.
//! [Black1999 p:13 s:4.3] For the related NH family, an XOR in place of
//! the inner or the outer addition increases the collision probability
//! by a large amount.

use cellgov_exec::PpuFingerprint;
use cellgov_ps3_abi::hw::ppu::{FPR_COUNT, GPR_COUNT, VR_COUNT};

/// Number of 64-bit lanes the hash reads from one state.
pub const LANE_COUNT: usize = LANE_SUPERVISOR + 1;

/// Lane of the link register; GPR `k` is lane `k`.
pub const LANE_LR: usize = GPR_COUNT;
/// Lane of the count register.
pub const LANE_CTR: usize = GPR_COUNT + 1;
/// Lane of the fixed-point exception register.
pub const LANE_XER: usize = GPR_COUNT + 2;
/// Lane of the condition register, zero-extended.
pub const LANE_CR: usize = GPR_COUNT + 3;
/// Lane of the reservation tag: 0 for none, 1 for a held line.
pub const LANE_RESERVATION_TAG: usize = GPR_COUNT + 4;
/// Lane of the reservation line address, 0 for none.
pub const LANE_RESERVATION_LINE: usize = GPR_COUNT + 5;
/// Lane of the floating-point status and control register, zero-extended.
pub const LANE_FPSCR: usize = GPR_COUNT + 6;
/// Lane of the AltiVec VR-usage mask, zero-extended.
pub const LANE_VRSAVE: usize = GPR_COUNT + 7;
/// Lane of FPR 0; FPR `k` is lane `LANE_FPR0 + k`.
pub const LANE_FPR0: usize = GPR_COUNT + 8;
/// Lane of the high half of VR 0; VR `k` takes lanes `LANE_VR0 + 2k`
/// (bits 0:63) and `LANE_VR0 + 2k + 1` (bits 64:127).
pub const LANE_VR0: usize = LANE_FPR0 + FPR_COUNT;
/// Lane of the vector status and control register, zero-extended.
pub const LANE_VSCR: usize = LANE_VR0 + 2 * VR_COUNT;
/// Lane of the supervisor registers' digest, or of the unit-use MSR bits
/// for a thread with no supervisor registers.
pub const LANE_SUPERVISOR: usize = LANE_VSCR + 1;

/// Number of keys: one additive key and one multiplier per lane.
pub const KEY_COUNT: usize = LANE_COUNT + 1;

/// The seed of the SplitMix64 stream that [`KEYS`] comes from.
pub const KEY_SEED: u64 = 0;

/// The keys: key `k` of the [`cellgov_mem::indexed_key`] stream from
/// [`KEY_SEED`].
///
/// `KEYS[0]` is the additive key, and `KEYS[i + 1]` multiplies lane `i`.
/// Each of these changes the hash scheme:
///
/// - a change to the seed
/// - a change to the lane order
pub const KEYS: [u128; KEY_COUNT] = indexed_keys(KEY_SEED);

/// The domain tag [`SCHEME_ID`] starts from.
///
/// The derivation reads the lane count and the keys. When those stay
/// the same, a change to one of these items needs a new version suffix:
///
/// - [`lanes`], [`accumulate_with`] or [`finish`]
/// - [`SUPERVISOR_KEYS`] or [`supervisor_lane`]
/// - the word order of [`crate::supervisor::SupervisorState::words`]
pub const SCHEME_TAG: &[u8] = b"cellgov-ppu-multilinear/v5";

/// The id of the multilinear hash scheme.
pub const SCHEME_ID: u64 = scheme_id(SCHEME_TAG, &KEYS);

/// FNV-1a over `tag`, then [`LANE_COUNT`] as eight LE bytes, then each
/// key in order as sixteen LE bytes.
pub const fn scheme_id(tag: &[u8], keys: &[u128; KEY_COUNT]) -> u64 {
    let mut h = cellgov_mem::Fnv1aHasher::new();
    h.write(tag);
    h.write(&(LANE_COUNT as u64).to_le_bytes());
    let mut i = 0;
    while i < KEY_COUNT {
        h.write(&keys[i].to_le_bytes());
        i += 1;
    }
    h.finish()
}

/// Keys 0 to `N - 1` of the [`cellgov_mem::indexed_key`] stream from `seed`.
#[inline]
const fn indexed_keys<const N: usize>(seed: u64) -> [u128; N] {
    let mut keys = [0u128; N];
    let mut k = 0;
    while k < N {
        keys[k] = cellgov_mem::indexed_key(seed, k as u64);
        k += 1;
    }
    keys
}

/// The key set of the [`cellgov_mem::indexed_key`] stream from `seed`.
///
/// [`KEYS`] is the set for [`KEY_SEED`].
pub fn derive_keys(seed: u64) -> [u128; KEY_COUNT] {
    indexed_keys(seed)
}

/// The lanes of the state that `fp` describes, in the order of the
/// module table.
pub fn lanes(fp: &PpuFingerprint) -> [u64; LANE_COUNT] {
    let mut out = [0u64; LANE_COUNT];
    out[..GPR_COUNT].copy_from_slice(&fp.gpr);
    out[LANE_LR] = fp.lr;
    out[LANE_CTR] = fp.ctr;
    out[LANE_XER] = fp.xer;
    out[LANE_CR] = u64::from(fp.cr);
    (out[LANE_RESERVATION_TAG], out[LANE_RESERVATION_LINE]) =
        reservation_lanes(fp.reservation_line);
    out[LANE_FPSCR] = u64::from(fp.fpscr);
    out[LANE_VRSAVE] = u64::from(fp.vrsave);
    out[LANE_FPR0..LANE_VR0].copy_from_slice(&fp.fpr);
    for (k, &v) in fp.vr.iter().enumerate() {
        (out[LANE_VR0 + 2 * k], out[LANE_VR0 + 2 * k + 1]) = vr_lanes(v);
    }
    out[LANE_VSCR] = u64::from(fp.vscr);
    out[LANE_SUPERVISOR] = fp.supervisor;
    out
}

/// Number of 64-bit words [`supervisor_lane`] reads from a supervisor
/// block.
///
/// [`crate::supervisor::SupervisorState::words`] gives the order: 11
/// register words, two words for each of the 64 SLB entries, 4
/// partition words, then the external exception word.
pub const SUPERVISOR_WORDS: usize = 11 + 2 * 64 + 4 + 1;

/// The seed of the SplitMix64 stream that [`SUPERVISOR_KEYS`] comes from.
pub const SUPERVISOR_KEY_SEED: u64 = 1;

/// The keys of the supervisor digest: an additive key, then one
/// multiplier per word, from the stream at [`SUPERVISOR_KEY_SEED`].
pub const SUPERVISOR_KEYS: [u128; SUPERVISOR_WORDS + 1] = indexed_keys(SUPERVISOR_KEY_SEED);

/// The supervisor lane of a block whose words are `words`: the high
/// half of their Multilinear-128 accumulator under [`SUPERVISOR_KEYS`].
pub fn supervisor_lane(words: &[u64; SUPERVISOR_WORDS]) -> u64 {
    let mut acc = SUPERVISOR_KEYS[0];
    for (key, &w) in SUPERVISOR_KEYS[1..].iter().zip(words) {
        acc = acc.wrapping_add(key.wrapping_mul(u128::from(w)));
    }
    finish(acc)
}

/// The high-half and low-half lanes of a vector register.
#[inline]
pub fn vr_lanes(v: u128) -> (u64, u64) {
    ((v >> 64) as u64, v as u64)
}

/// The tag and line-address lanes of a reservation.
#[inline]
pub fn reservation_lanes(line: Option<u64>) -> (u64, u64) {
    match line {
        None => (0, 0),
        Some(addr) => (1, addr),
    }
}

/// The change to an accumulator under [`KEYS`] when lane `lane` moves
/// from `old` to `new`.
///
/// The accumulator is linear in each lane modulo 2^128, so the change
/// is exact, and changes to several lanes add in any order.
#[inline]
pub fn lane_delta(lane: usize, old: u64, new: u64) -> u128 {
    KEYS[lane + 1].wrapping_mul(u128::from(new).wrapping_sub(u128::from(old)))
}

/// The 128-bit accumulator of `lanes` under `keys`.
pub fn accumulate_with(keys: &[u128; KEY_COUNT], lanes: &[u64; LANE_COUNT]) -> u128 {
    let mut acc = keys[0];
    for (key, &lane) in keys[1..].iter().zip(lanes) {
        acc = acc.wrapping_add(key.wrapping_mul(u128::from(lane)));
    }
    acc
}

/// The 128-bit accumulator of `lanes` under [`KEYS`].
pub fn accumulate(lanes: &[u64; LANE_COUNT]) -> u128 {
    accumulate_with(&KEYS, lanes)
}

/// The hash of an accumulator: its high 64 bits.
#[inline]
pub fn finish(acc: u128) -> u64 {
    (acc >> 64) as u64
}

/// The hash of `lanes` under [`KEYS`].
pub fn hash(lanes: &[u64; LANE_COUNT]) -> u64 {
    finish(accumulate(lanes))
}

#[cfg(test)]
#[path = "tests/multilinear_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/supervisor_lane_tests.rs"]
mod supervisor_lane_tests;

#[cfg(test)]
#[path = "tests/unit_use_lane_tests.rs"]
mod unit_use_lane_tests;
