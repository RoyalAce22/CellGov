//! A touch that finds the touch queue full holds the thread, and takes
//! its request at its turn. A load in the run waits for that request. A
//! later load waits as long after it issues as the last such touch's turn
//! came after its hold.
//!
//! The evidence is the `ppu_issue_touch_run` and
//! `ppu_issue_touch_run_loads` captures, which the doc of
//! [`k::PPU_TOUCH_FULL_INTERVAL_CYCLES`] describes, and the
//! `ppu_issue_touch_run_distance` capture, which the doc of
//! [`Caches::touch_wait`] describes.

use super::{Caches, Operand, Touched};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The first of the touched lines. No test reaches a line before it
/// starts.
const FIRST: u64 = 0x100_0000;

/// The cycle the first touch runs. Each later touch runs a cycle later.
const T: u64 = 10;

/// Line `j` of a run of touches, each from memory in an L1 set of its own.
const fn line(j: u64) -> u64 {
    FIRST + j * k::PPU_CACHE_LINE_BYTES
}

/// The results of touches of lines 0 to `count - 1`, one a cycle, and
/// the cycle line 0 arrives.
fn run(count: u64) -> (Caches, Vec<Touched>, u64) {
    let mut caches = Caches::new();
    let touched: Vec<Touched> = (0..count)
        .map(|j| caches.touch_after(T + j, line(j), Some(line(j)), 0))
        .collect();
    let first = caches.arrival(T, Operand::untranslated(line(0), 8));
    (caches, touched, first)
}

/// The cycle the second touch past a full queue runs.
#[derive(Debug, Clone, Copy)]
enum Tenth {
    /// A cycle after the touch before it.
    NextCycle,
    /// This many cycles after the hold of the touch before it.
    AfterNinthHold(u64),
}

/// The cycle that holds the second touch past a full queue.
#[derive(Debug, Clone, Copy)]
enum Hold {
    /// [`k::PPU_TOUCH_FULL_INTERVAL_CYCLES`] after the touch before it.
    FullInterval,
    /// The arrival of the second touch's line, the first in the queue.
    SecondLine,
    /// The touch's own cycle.
    OwnCycle,
}

#[test]
fn a_touch_past_a_full_queue_waits_for_the_first_line_and_the_next_for_the_sooner_of_the_next_line_and_the_full_interval_but_not_before_it_runs(
) {
    let entries = k::PPU_TOUCH_QUEUE_ENTRIES;
    let late = k::PPU_TOUCH_FULL_INTERVAL_CYCLES + 8;
    let rows = [
        (
            "memory lines in a row",
            false,
            Tenth::NextCycle,
            Hold::FullInterval,
        ),
        (
            "memory lines, the tenth past the full interval",
            false,
            Tenth::AfterNinthHold(late),
            Hold::OwnCycle,
        ),
        (
            "L2 lines in a row",
            true,
            Tenth::NextCycle,
            Hold::SecondLine,
        ),
    ];
    for (name, in_l2, tenth_at, hold) in rows {
        let mut caches = Caches::new();
        if in_l2 {
            for j in 0..=entries as u64 + 1 {
                caches.zero(0, line(j));
            }
        }
        let mut touched: Vec<Touched> = (0..=entries as u64)
            .map(|j| caches.touch_after(T + j, line(j), Some(line(j)), 0))
            .collect();
        for (j, t) in touched.iter().take(entries).enumerate() {
            assert_eq!(t.held, T + j as u64, "{name}: touch {j} finds a free entry");
        }
        let first = caches.arrival(T, Operand::untranslated(line(0), 8));
        let second = caches.arrival(T, Operand::untranslated(line(1), 8));
        let ninth = touched[entries].held;
        let j = entries as u64 + 1;
        let t = match tenth_at {
            Tenth::NextCycle => T + j,
            Tenth::AfterNinthHold(after) => ninth + after,
        };
        touched.push(caches.touch_after(t, line(j), Some(line(j)), 0));
        let interval = ninth + k::PPU_TOUCH_FULL_INTERVAL_CYCLES;
        assert_eq!(ninth, first, "{name}: the ninth touch waits for line 0");
        let want = match hold {
            Hold::FullInterval => {
                assert!(interval < second, "{name}: line 1 comes later");
                interval
            }
            Hold::SecondLine => {
                assert!(second < interval, "{name}: line 1 comes sooner");
                second
            }
            Hold::OwnCycle => {
                let t = ninth + late;
                assert!(
                    interval < t && t < second,
                    "{name}: the queue is still full"
                );
                t
            }
        };
        assert_eq!(touched[entries + 1].held, want, "{name}: {hold:?}");
    }
}

#[test]
fn a_touch_past_a_full_queue_takes_its_request_at_its_turn() {
    let entries = k::PPU_TOUCH_QUEUE_ENTRIES as u64;
    let (_, touched, _) = run(entries + 2);
    let turn = |j: u64| T + j * k::PPU_TOUCH_INTERVAL_CYCLES;
    let tenth = touched[k::PPU_TOUCH_QUEUE_ENTRIES + 1];
    assert!(tenth.held < turn(entries + 1));
    assert_eq!(tenth.accepted, turn(entries + 1));
}

#[test]
fn a_touch_that_finds_a_free_entry_again_holds_nothing_and_ends_the_full_interval() {
    let entries = k::PPU_TOUCH_QUEUE_ENTRIES as u64;
    let full = k::PPU_TOUCH_FULL_INTERVAL_CYCLES;
    let (mut caches, _, _) = run(entries + 2);
    let late = caches.touch_free() + 10 * k::PPU_MEMORY_LOAD_USE_CYCLES;
    let after = caches.touch_after(late, line(entries + 2), Some(line(entries + 2)), 0);
    assert_eq!(after.held, late);
    assert_eq!(after.accepted, late);
    assert_eq!(
        caches.touch_wait(late),
        late,
        "the touch leaves the next load nothing that the full run owed"
    );
    for j in 1..entries {
        let l = line(entries + 2 + j);
        caches.touch_after(late + j, l, Some(l), 0);
    }
    let first = caches.arrival(late, Operand::untranslated(line(entries + 2), 8));
    let l = line(2 * entries + 2);
    let full_again = caches.touch_after(late + entries, l, Some(l), 0);
    assert_eq!(
        full_again.held, first,
        "the first full touch of a new run waits for its line"
    );
    // A touch in the cycle that frees its entry finds the entry free. The
    // touch after it starts a new run and waits for its line.
    let (mut caches, _, first) = run(entries);
    let second = caches.arrival(T, Operand::untranslated(line(1), 8));
    assert!(
        first + full < second,
        "line 1 comes after the full interval"
    );
    let at_free = caches.touch_after(first, line(entries), Some(line(entries)), 0);
    assert_eq!(at_free.held, first, "the entry frees in the touch's cycle");
    let next = caches.touch_after(first + 1, line(entries + 1), Some(line(entries + 1)), 0);
    assert_eq!(
        next.held, second,
        "a touch in the cycle its entry frees ends the full interval"
    );
}

/// When a load after a run past a full touch queue issues.
#[derive(Debug, Clone, Copy)]
enum LoadAt {
    /// Long after the last touch's request.
    Long,
    /// This many cycles after the last touch's hold.
    AfterHold(u64),
}

#[test]
fn a_load_after_a_full_touch_queue_waits_for_the_last_request_in_the_run_and_from_its_issue_what_the_last_sending_touch_owed_once_after_it(
) {
    let entries = k::PPU_TOUCH_QUEUE_ENTRIES as u64;
    let full = k::PPU_TOUCH_FULL_INTERVAL_CYCLES;
    // Each row: what comes between the run and the load, the touch's real
    // address, if any, and when the load issues. A touch that sends no
    // request keeps the wait.
    let rows = [
        ("nothing", None, LoadAt::Long),
        (
            "a touch of a line the L1 holds",
            Some(Some(line(0))),
            LoadAt::Long,
        ),
        ("a cancelled touch", Some(None), LoadAt::Long),
        ("nothing, at the hold", None, LoadAt::AfterHold(0)),
        ("nothing, in the run", None, LoadAt::AfterHold(full - 1)),
        ("nothing, past the run", None, LoadAt::AfterHold(full)),
    ];
    for (between, touch, at) in rows {
        let (mut caches, touched, _) = run(entries + 2);
        let last = touched[k::PPU_TOUCH_QUEUE_ENTRIES + 1];
        let owed = last.accepted - last.held;
        assert!(
            owed > full,
            "the last touch takes its request after the run"
        );
        let t = match at {
            LoadAt::Long => last.accepted + 100 * k::PPU_MEMORY_LOAD_USE_CYCLES,
            LoadAt::AfterHold(d) => last.held + d,
        };
        if let Some(ra) = touch {
            let sent = caches.touch_after(t - 1, line(0), ra, 0);
            assert_eq!(sent.fetch, None, "{between}: the touch sends no request");
        }
        let want = match at {
            LoadAt::AfterHold(d) if d < full => last.accepted,
            _ => t + owed,
        };
        assert_eq!(caches.touch_wait(t), want, "{between}");
        let next = want + 1;
        assert_eq!(
            caches.touch_wait(next),
            next,
            "{between}: the first load paid it"
        );
    }
}

#[test]
fn a_load_long_after_a_run_with_at_most_one_full_touch_waits_for_nothing() {
    let entries = k::PPU_TOUCH_QUEUE_ENTRIES as u64;
    for count in [entries, entries + 1] {
        let (mut caches, touched, _) = run(count);
        let last = touched[count as usize - 1];
        let late = last.accepted + 100 * k::PPU_MEMORY_LOAD_USE_CYCLES;
        assert_eq!(caches.touch_wait(late), late, "a run of {count} touches");
    }
}
