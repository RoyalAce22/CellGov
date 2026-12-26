//! The supervisor lane: its keys, its pinned values, and that every bit
//! of every supervisor register reaches the state hash.

use super::*;
use crate::mmu::Partition;
use crate::state::PpuState;
use crate::supervisor::{DataBreakpoint, SupervisorState};
use cellgov_exec::ExternalRaiser;
use cellgov_ps3_abi::hw::ppu_supervisor::{PPE_MSR_IGNORED, PPE_SLB_ENTRIES};
use std::collections::BTreeSet;

#[test]
fn supervisor_keys_are_distinct_nonzero_and_apart_from_the_lane_keys() {
    let distinct: BTreeSet<u128> = SUPERVISOR_KEYS.iter().copied().collect();
    assert_eq!(distinct.len(), SUPERVISOR_KEYS.len(), "two keys are equal");
    assert!(SUPERVISOR_KEYS.iter().all(|&k| k != 0), "a key is zero");
    assert!(
        KEYS.iter().all(|k| !distinct.contains(k)),
        "a supervisor key is also a lane key"
    );
}

#[test]
fn no_two_supervisor_multiplier_keys_cancel_modulo_2_pow_65() {
    let mask = (1u128 << 65) - 1;
    let mults = &SUPERVISOR_KEYS[1..];
    for (i, &a) in mults.iter().enumerate() {
        for (j, &b) in mults.iter().enumerate() {
            assert_ne!(
                a.wrapping_add(b) & mask,
                0,
                "words {i} and {j}: key sum is 0 mod 2^65"
            );
            if i != j {
                assert_ne!(
                    a.wrapping_sub(b) & mask,
                    0,
                    "words {i} and {j}: key difference is 0 mod 2^65"
                );
            }
        }
    }
}

/// A partition with every field away from [`Partition::INITIAL`]: a
/// 2^13-group page table at 16 MB, real mode over 256 MB at 256 MB, and
/// large pages of 64 KB (LP = 0) and 1 MB (LP = 1).
fn counting_partition() -> Partition {
    Partition::new(0x0100_0002, 1 << 28, 1 << 28, 0b1001).expect("a valid partition")
}

/// The block whose register and SLB words, in [`SupervisorState::words`]
/// order, are 1 through 139, with [`counting_partition`] and an external
/// exception after them. Its last two words, the DABR and the DABRX, are
/// 145 and 146.
fn counting_block() -> SupervisorState {
    let mut s = SupervisorState::new(1);
    s.srr0 = 2;
    s.srr1 = 3;
    s.dar = 4;
    s.dsisr = 5;
    s.dec = 6;
    s.dec_tb = 7;
    s.sprg = [8, 9, 10, 11];
    for (k, e) in s.slb.iter_mut().enumerate() {
        e.esid_v = 12 + 2 * k as u64;
        e.vsid_flags = 13 + 2 * k as u64;
    }
    s.partition = counting_partition();
    s.external = Some(ExternalRaiser::Return);
    s.breakpoint = DataBreakpoint {
        dabr: 145,
        dabrx: 146,
    };
    s
}

/// The position of the external exception word.
const EXTERNAL_WORD: usize = 143;

#[test]
fn supervisor_lane_wire_format_golden() {
    let mut counting: [u64; SUPERVISOR_WORDS] = std::array::from_fn(|i| i as u64 + 1);
    counting[139..=EXTERNAL_WORD].copy_from_slice(&[0x0100_0002, 1 << 28, 1 << 28, 0b1001, 1]);
    assert_eq!(
        counting_block().words(),
        counting,
        "the word order is part of the hash scheme"
    );
    let both = SupervisorState {
        mediated: true,
        ..counting_block()
    };
    assert_eq!(
        both.words()[EXTERNAL_WORD],
        0b11,
        "bit 0 is the external exception, bit 1 the mediated one"
    );
    let handler = SupervisorState {
        external: Some(ExternalRaiser::Handler),
        ..counting_block()
    };
    assert_eq!(
        handler.words()[EXTERNAL_WORD],
        0b101,
        "bit 2 is the raise of the handler"
    );
    assert_eq!(
        SupervisorState::new(0).digest(),
        0xA306_9F01_C331_17EE,
        "written by hand in the same commit as the change that moves it"
    );
    assert_eq!(
        counting_block().digest(),
        0xF9B4_8C9A_0288_4B0E,
        "written by hand in the same commit as the change that moves it"
    );
    // The counting block's MSR word 1 is MSR[LE], which the thread drops.
    // [CBE-Handbook p:739 s:A.2.5] A write to MSR[LE] or MSR[ILE] has no effect on the PPE.
    let mut state = PpuState::new();
    state.set_supervisor(Some(counting_block()));
    assert_eq!(state.supervisor().map(|s| s.msr), Some(0));
    let mut big_endian = PpuState::new();
    big_endian.set_supervisor(Some(SupervisorState {
        msr: 0,
        ..counting_block()
    }));
    assert_eq!(state.state_hash(), big_endian.state_hash());
    assert_eq!(
        state.state_hash(),
        0x0E1D_E4B6_E7B1_793B,
        "written by hand in the same commit as the change that moves it"
    );
}

/// A named supervisor field, its width in bits, and how to flip one of
/// its bits.
type FieldFlip = (String, u32, Box<dyn Fn(&mut SupervisorState, u32)>);

fn field(
    name: String,
    width: u32,
    flip: impl Fn(&mut SupervisorState, u32) + 'static,
) -> FieldFlip {
    (name, width, Box::new(flip))
}

fn field_flips() -> Vec<FieldFlip> {
    let mut out = vec![
        field("msr".into(), 64, |s, b| s.msr ^= 1u64 << b),
        field("srr0".into(), 64, |s, b| s.srr0 ^= 1u64 << b),
        field("srr1".into(), 64, |s, b| s.srr1 ^= 1u64 << b),
        field("dar".into(), 64, |s, b| s.dar ^= 1u64 << b),
        field("dsisr".into(), 32, |s, b| s.dsisr ^= 1u32 << b),
        field("dec".into(), 32, |s, b| s.dec ^= 1u32 << b),
        field("dec_tb".into(), 64, |s, b| s.dec_tb ^= 1u64 << b),
        field("external".into(), 1, |s, _| {
            s.external = s.external.is_none().then_some(ExternalRaiser::Return);
        }),
        field("mediated".into(), 1, |s, _| s.mediated = !s.mediated),
        field("dabr".into(), 64, |s, b| s.breakpoint.dabr ^= 1u64 << b),
        field("dabrx".into(), 64, |s, b| s.breakpoint.dabrx ^= 1u64 << b),
    ];
    for k in 0..4 {
        out.push(field(format!("sprg{k}"), 64, move |s, b| {
            s.sprg[k] ^= 1u64 << b;
        }));
    }
    for k in 0..PPE_SLB_ENTRIES {
        out.push(field(format!("slb{k}.esid_v"), 64, move |s, b| {
            s.slb[k].esid_v ^= 1u64 << b;
        }));
        out.push(field(format!("slb{k}.vsid_flags"), 64, move |s, b| {
            s.slb[k].vsid_flags ^= 1u64 << b;
        }));
    }
    out
}

#[test]
fn every_bit_of_every_supervisor_field_moves_the_state_hash() {
    let mut state = PpuState::new();
    state.set_supervisor(Some(SupervisorState::new(0)));
    let base = state.state_hash();
    let mut hashes = vec![base];
    let mut ignored = 0usize;
    for (name, width, flip) in field_flips() {
        for bit in 0..width {
            let mut flipped = state.clone();
            flipped
                .update_supervisor(|s| flip(s, bit))
                .expect("the state holds supervisor registers");
            let h = flipped.state_hash();
            if name == "msr" && PPE_MSR_IGNORED & (1u64 << bit) != 0 {
                // [CBE-Handbook p:739 s:A.2.5] A write to MSR[LE] or MSR[ILE] has no effect on the PPE.
                assert_eq!(h, base, "{name} bit {bit}");
                assert_eq!(
                    flipped.supervisor().map(|s| s.msr),
                    Some(0),
                    "{name} bit {bit}"
                );
                assert!(flipped.hash_is_current(), "{name} bit {bit}");
                ignored += 1;
                continue;
            }
            assert_ne!(h, base, "{name} bit {bit}");
            assert!(flipped.hash_is_current(), "{name} bit {bit}");
            assert_eq!(h, hash(&lanes(&flipped.fingerprint())), "{name} bit {bit}");
            hashes.push(h);
        }
    }
    assert_eq!(ignored, 2, "MSR[ILE] and MSR[LE]");
    // Eleven 64-bit registers less the MSR bits the PPE ignores, DSISR and
    // DEC, the external and mediated external exceptions, and two words
    // per SLB entry.
    assert_eq!(
        hashes.len(),
        1 + 11 * 64 - PPE_MSR_IGNORED.count_ones() as usize + 2 * 32 + 2 + 2 * 64 * PPE_SLB_ENTRIES
    );
    let n = hashes.len();
    hashes.sort_unstable();
    hashes.dedup();
    assert_eq!(
        hashes.len(),
        n,
        "two single-bit supervisor states share a hash"
    );
}

#[test]
fn each_partition_field_moves_the_state_hash() {
    let initial = Partition::INITIAL;
    let lb = initial.lb();
    let changed = [
        ("page table", Partition::new(0, initial.rm_limit(), 0, lb)),
        (
            "sdr1",
            Partition::new(0x0100_0000, initial.rm_limit(), 0, lb),
        ),
        ("rm_limit", Partition::new(0, 1 << 28, 0, lb)),
        ("rm_offset", Partition::new(0, 1 << 28, 1 << 28, lb)),
        ("lb", Partition::new(0, initial.rm_limit(), 0, 0b1001)),
    ];
    let mut state = PpuState::new();
    state.set_supervisor(Some(SupervisorState::new(0)));
    let base = state.state_hash();
    let mut seen = vec![base];
    for (name, partition) in changed {
        let partition = partition.expect("a valid partition");
        let mut moved = state.clone();
        moved
            .update_supervisor(|s| s.partition = partition)
            .expect("the state holds supervisor registers");
        assert!(moved.hash_is_current(), "{name}");
        assert_ne!(moved.state_hash(), base, "{name}");
        seen.push(moved.state_hash());
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 6, "two partitions share a hash");
}
