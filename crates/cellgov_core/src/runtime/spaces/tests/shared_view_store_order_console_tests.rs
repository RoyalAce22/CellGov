//! Stores through two views of one segment, held to the
//! `ppu_shm_alias_order` console capture.
//!
//! The console probe maps one shared-memory segment at X and at Y. Each
//! trial writes a fill through X, then stores in program order through
//! the two mappings, then reads the word back through X and through Y.
//! The replay commits those stores as one batch of shared writes into two
//! views of one segment in one space, and reads the word in each view.
//!
//! - case 0: a word through X, a word through Y;
//! - case 1: a word through Y, a word through X;
//! - case 2: a word through X, a word through Y, a word through X;
//! - case 3: a word through X, a halfword through Y over its low half.
//!
//! Each case counts the trials whose word through X, and then through Y,
//! holds what the stores leave: the bytes of the last store over each
//! byte.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_time::{Budget, GuestTicks};

use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::state::Runtime;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_shm_alias_order";

const CASES: usize = 4;

/// The probe's payload: 18 words.
const WORDS: usize = 18;

/// The two views of the segment, in one space.
const X: u64 = 0x2000;
const Y: u64 = 0x2100;
const SEG_SIZE: u64 = 0x40;

/// The segment offset of case `c`'s word.
fn line(c: usize) -> u64 {
    0x10 * c as u64
}

/// The fill the probe writes through X before each trial.
const SENT: u32 = 0xA5A5_A5A5;

/// One store of the probe: the view it goes through, the bytes, and the
/// offset of the first byte from the word.
struct Store {
    via_y: bool,
    offset: u64,
    bytes: Vec<u8>,
}

fn word(via_y: bool, value: u32) -> Store {
    Store {
        via_y,
        offset: 0,
        bytes: value.to_be_bytes().to_vec(),
    }
}

/// The stores of case `c`'s trial `i` in program order, and the word that
/// they leave in both views. The values are the probe's.
fn trial_stores(c: usize, i: u32) -> (Vec<Store>, u32) {
    let base = 0x1122_3300u32 + ((c as u32) << 4);
    let a = base.wrapping_mul(0x0101_0101).wrapping_add(i);
    let b = 0x8000_0000u32 + ((c as u32) << 8) + i;
    let third = 0x4000_0000u32 + ((c as u32) << 8) + i;
    match c {
        0 => (vec![word(false, a), word(true, b)], b),
        1 => (vec![word(true, a), word(false, b)], b),
        2 => (
            vec![word(false, a), word(true, b), word(false, third)],
            third,
        ),
        _ => (
            vec![
                word(false, a),
                Store {
                    via_y: true,
                    offset: 2,
                    bytes: (b as u16).to_be_bytes().to_vec(),
                },
            ],
            (a & 0xFFFF_0000) | (b & 0xFFFF),
        ),
    }
}

/// The captured payload as big-endian words.
fn console_words() -> Vec<u32> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    assert_eq!(payload.len(), 4 * WORDS);
    payload
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| u32::from_be_bytes(*w))
        .collect()
}

/// Commits the fill as one batch, then `stores` as one batch.
#[derive(Clone)]
struct Emitter {
    id: UnitId,
    batches: Vec<Vec<(u64, Vec<u8>)>>,
    next: usize,
}

impl ExecutionUnit for Emitter {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        if self.next < self.batches.len() {
            UnitStatus::Runnable
        } else {
            UnitStatus::Finished
        }
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        for (addr, bytes) in &self.batches[self.next] {
            let range = ByteRange::new(GuestAddr::new(*addr), bytes.len() as u64)
                .expect("a range inside the view");
            effects.push(Effect::shared_write(
                range,
                WritePayload::new(bytes.clone()),
                self.id,
                GuestTicks::ZERO,
            ));
        }
        self.next += 1;
        ExecutionStepResult::spent(YieldReason::BudgetExhausted, budget)
    }

    fn snapshot(&self) {}
}

/// Runs case `c`'s trial `i`, and returns whether the word reads as the
/// stores leave it through X and through Y.
fn run_trial(c: usize, i: u32) -> [bool; 2] {
    let (stores, want) = trial_stores(c, i);
    let view = |via_y: bool| (if via_y { Y } else { X }) + line(c);
    let fill = vec![(view(false), SENT.to_be_bytes().to_vec())];
    let stored = stores
        .iter()
        .map(|s| (view(s.via_y) + s.offset, s.bytes.clone()))
        .collect();
    let mut rt = Runtime::new(GuestMemory::new(0x100), Budget::new(100), 100);
    rt.register_shared_mapping(
        1,
        SEG_SIZE,
        &[(AddressSpaceId::BOOT, X), (AddressSpaceId::BOOT, Y)],
    )
    .expect("two views of one fresh key");
    rt.register_unit_with(|id| Emitter {
        id,
        batches: vec![fill, stored],
        next: 0,
    });
    for batch in ["the fill", "the stores"] {
        let mut step = rt.step().expect("the emitter's step");
        rt.commit_step(&mut step)
            .unwrap_or_else(|e| panic!("case {c} trial {i}: {batch} commits: {e:?}"));
    }
    [false, true].map(|via_y| {
        let at = ByteRange::new(GuestAddr::new(view(via_y)), 4).expect("a word");
        let read = rt.memory().read(at).expect("a mapped word");
        read.as_ref() == want.to_be_bytes()
    })
}

#[test]
fn the_later_store_wins_in_both_views_of_one_segment_as_on_the_console() {
    let words = console_words();
    assert_eq!((words[0], words[1]), (0, 0), "the probe ran every step");
    assert_ne!(words[4], words[5], "the segment is at two addresses");
    let trials = words[2];
    for (c, counts) in (0..CASES).map(|c| (c, [words[6 + 2 * c], words[7 + 2 * c]])) {
        assert_eq!(
            counts, [trials; 2],
            "case {c}: the console's answer in every trial"
        );
        let mut seen = [0u32; 2];
        for i in 0..trials {
            for (count, read) in seen.iter_mut().zip(run_trial(c, i)) {
                *count += u32::from(read);
            }
        }
        assert_eq!(seen, counts, "case {c}");
    }
}
