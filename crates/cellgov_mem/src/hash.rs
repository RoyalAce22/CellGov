//! FNV-1a hashing and the Multilinear-128 arithmetic for state snapshots.
//! No hash takes a randomized seed, so the output is stable across
//! platforms, runs, and Rust versions for a given input.
//!
//! Multi-byte values must be serialized in a fixed byte order before
//! being fed in -- the byte stream is the contract, not the in-memory
//! representation. CellGov uses little-endian for state-hash payloads
//! (see `sync_state_hash` for the canonical layout).
//!
//! # Multilinear-128
//!
//! A Multilinear-128 hash reads a state as a fixed-length vector of
//! 64-bit lanes. Under a key set it computes
//!
//! ```text
//! acc  = keys[0] + sum over i of keys[i + 1] * lane[i]      (mod 2^128)
//! hash = acc >> 64
//! ```
//!
//! A scheme that hashes with these functions owns its lanes, its keys
//! and its version tag. A change to these functions changes the hash of
//! each such scheme, so each scheme's tag needs a new version.
//!
//! ## Collision bound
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
//! The bound holds only while these conditions stay true:
//!
//! - The scheme's lane encoding is fixed-length and injective.
//! - No state that the runtime produces depends on the keys. The scheme
//!   fixes the keys, and the bound is over the key draw. A fixed key keeps the
//!   bound while nothing that picks the input knows the key
//!   [CarterWegman1979 p:147 s:Properties of Universal Classes]. So a
//!   hash value must not steer which states the runtime produces.
//!
//! ## Why the accumulator is 128 bits
//!
//! With a 64-bit accumulator and 64-bit keys, the theorem covers one
//! output bit. Two lanes that each change in bit 63 change the sum by
//! `(k_a + k_b) * 2^63`, which is 0 modulo 2^64 when `k_a` and `k_b`
//! have the same parity. [`multilinear_accumulate`] adds the terms.
//! [Black1999 p:13 s:4.3] For the related NH family, an XOR in place of
//! the inner or the outer addition increases the collision probability
//! by a large amount.

/// FNV-1a offset basis (64-bit).
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a prime (64-bit).
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a hash of a byte sequence. Empty input returns the offset basis.
#[inline]
pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = FNV_OFFSET;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

/// Incremental FNV-1a hasher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fnv1aHasher {
    state: u64,
}

impl Fnv1aHasher {
    /// Create a new hasher seeded with the FNV offset basis.
    #[inline]
    pub const fn new() -> Self {
        Self { state: FNV_OFFSET }
    }

    /// Feed bytes into the hash.
    #[inline]
    pub const fn write(&mut self, bytes: &[u8]) {
        let mut i = 0;
        while i < bytes.len() {
            self.state ^= bytes[i] as u64;
            self.state = self.state.wrapping_mul(FNV_PRIME);
            i += 1;
        }
    }

    /// Return the current hash value. Borrows so an in-progress hash
    /// can be observed without consuming the hasher.
    ///
    /// This type is not a `core::hash::Hasher`: that trait's default
    /// `write_u32` / `write_u64` / `write_usize` call `to_ne_bytes`,
    /// which differs between LE and BE hosts. Callers feeding
    /// multi-byte values must serialize them in a fixed byte order
    /// (CellGov uses little-endian) before invoking [`Self::write`].
    #[inline]
    pub const fn finish(&self) -> u64 {
        self.state
    }
}

impl Default for Fnv1aHasher {
    fn default() -> Self {
        Self::new()
    }
}

/// The SplitMix64 state increment.
const SPLITMIX64_GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;

/// The SplitMix64 finalizer of one state.
#[inline]
pub(crate) const fn splitmix64_mix(state: u64) -> u64 {
    let mut z = state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Key `k` of a Multilinear-128 key stream, computed in O(1).
///
/// The stream is the SplitMix64 stream that starts at `seed`: key `k`
/// holds output `2k + 1` in its high half and output `2k + 2` in its low
/// half, where output `n` is the finalizer of `seed + n * GAMMA`
/// (wrapping). A table built by walking the stream in order holds the
/// same key at index `k`. `2k` wraps, so key `k + 2^63` equals key `k`.
///
/// A lane space with no fixed size, such as one lane per unit id, takes
/// its keys from here instead of from a table.
#[inline]
pub const fn indexed_key(seed: u64, k: u64) -> u128 {
    let n = k.wrapping_mul(2);
    let hi = splitmix64_mix(seed.wrapping_add(n.wrapping_add(1).wrapping_mul(SPLITMIX64_GAMMA)));
    let lo = splitmix64_mix(seed.wrapping_add(n.wrapping_add(2).wrapping_mul(SPLITMIX64_GAMMA)));
    ((hi as u128) << 64) | lo as u128
}

/// The Multilinear-128 accumulator of `lanes` under `keys`.
///
/// `keys[0]` is the additive key, and `keys[i + 1]` multiplies
/// `lanes[i]`. The compiler rejects a key set that does not hold exactly
/// one key more than the lanes. So no lane drops and no index fails.
#[inline]
pub fn multilinear_accumulate<const K: usize, const L: usize>(
    keys: &[u128; K],
    lanes: &[u64; L],
) -> u128 {
    // The index and the slice below are in bounds because K = L + 1 >= 1.
    const {
        assert!(
            K == L + 1,
            "a Multilinear-128 key set holds one key more than its lanes"
        )
    };
    let mut acc = keys[0];
    for (key, &lane) in keys[1..].iter().zip(lanes) {
        acc = acc.wrapping_add(key.wrapping_mul(u128::from(lane)));
    }
    acc
}

/// The change to a Multilinear-128 accumulator when the lane that `key`
/// multiplies moves from `old` to `new`.
///
/// The accumulator is linear in each lane modulo 2^128, so the change
/// is exact, and changes to several lanes add in any order.
#[inline]
pub const fn multilinear_lane_delta(key: u128, old: u64, new: u64) -> u128 {
    key.wrapping_mul((new as u128).wrapping_sub(old as u128))
}

/// The Multilinear-128 hash of an accumulator: its high 64 bits.
#[inline]
pub const fn multilinear_finish(acc: u128) -> u64 {
    (acc >> 64) as u64
}

/// The Multilinear-128 hash of `lanes` under `keys`, which hold one key
/// more than the lanes, as [`multilinear_accumulate`] requires.
#[inline]
pub fn multilinear_hash<const K: usize, const L: usize>(keys: &[u128; K], lanes: &[u64; L]) -> u64 {
    multilinear_finish(multilinear_accumulate(keys, lanes))
}

#[cfg(test)]
#[path = "tests/hash_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/multilinear_tests.rs"]
mod multilinear_tests;

#[cfg(test)]
#[path = "tests/indexed_key_tests.rs"]
mod indexed_key_tests;
