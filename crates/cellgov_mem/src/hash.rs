//! Deterministic FNV-1a and Multilinear-128 arithmetic for state snapshots.
//!
//! Serialize multi-byte values in the scheme's fixed byte order. State
//! snapshots use little-endian bytes. Changes to these operations require
//! new version tags for the schemes that use them.
//!
//! The Multilinear-128 bound assumes fixed-length, injective lane encodings
//! and inputs independent of the key draw. Keep the result out of runtime
//! decisions that select which states to produce.
//!
//! Facts: `topic:state_hash`.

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

    /// Read the current hash without consuming the hasher.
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

/// Read key `k` from the SplitMix64 stream in O(1).
///
/// The stream starts at `seed`. Key `k` combines outputs `2k + 1` and
/// `2k + 2` in high-to-low order. The key index repeats every `2^63`.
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
/// one key more than the lanes.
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

/// Compute the exact accumulator change for one lane modulo 2^128.
/// Changes to separate lanes add in any order.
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
