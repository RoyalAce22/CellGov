//! Which data ERAT lookups hit across batches beside a sibling that
//! blocks and wakes ([`PpeTiming::set_siblings`]).

use crate::timing::PpeTiming;
use cellgov_event::UnitId;
use cellgov_exec::{DeratClass, PpeIssuePressure};

/// One step of a row.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// A lookup of 4 KB block `n`, and whether it hits.
    Look(u64, bool),
    /// A batch beside the runnable sibling, whose class 0 holds the ways
    /// and the use count given.
    Beside(u8, u32),
    /// A batch with no sibling runnable, given the blocked sibling's class
    /// 0 with the ways and the use count given.
    Blocked(u8, u32),
    /// A batch with no sibling runnable and no sibling named.
    Unnamed,
}

#[test]
fn a_blocked_sibling_s_lookups_count_by_when_the_sibling_made_them() {
    use Step::{Beside, Blocked, Look, Unnamed};
    // Blocks 0 and 32 share class 0 of the ERAT. Each row: its name and its
    // steps. Rows are sorted by name.
    let rows: [(&str, &[Step]); 3] = [
        (
            "a batch with no sibling named keeps the sibling's entries as seen",
            &[
                Beside(0, 0),
                Look(0, false),
                Look(32, false),
                Beside(1, 1),
                Look(32, true),
                Look(0, false),
                Unnamed,
                Beside(1, 2),
                Look(0, true),
                Look(32, false),
            ],
        ),
        (
            "a blocked sibling's last lookup counts before the thread's lookups alone",
            &[
                Beside(0, 0),
                Look(0, false),
                Look(32, false),
                Blocked(1, 1),
                Look(32, true),
                Look(0, false),
                Beside(1, 1),
                Look(0, true),
                Look(32, true),
            ],
        ),
        (
            "a sibling's lookup after it wakes counts after the thread's lookups alone",
            &[
                Beside(0, 0),
                Look(0, false),
                Look(32, false),
                Blocked(0, 0),
                Look(0, true),
                Look(32, true),
                Beside(1, 1),
                Look(32, true),
                Look(0, false),
            ],
        ),
    ];
    for (name, steps) in rows {
        let mut timing = PpeTiming::new();
        for (i, &step) in steps.iter().enumerate() {
            match step {
                Look(block, hit) => {
                    let cost = timing.caches_mut().block_translation(block << 12);
                    assert_eq!(cost == 0, hit, "{name}: step {i}, block {block}");
                }
                Beside(ways, uses) => timing.set_siblings(1, sibling(ways, uses)),
                Blocked(ways, uses) => timing.set_siblings(0, sibling(ways, uses)),
                Unnamed => timing.set_siblings(0, PpeIssuePressure::NONE),
            }
        }
    }
}

/// The pressure of sibling thread 1, whose class 0 holds `ways` entries
/// and `uses` lookups.
fn sibling(ways: u8, uses: u32) -> PpeIssuePressure {
    let mut derat = PpeIssuePressure::NONE.derat;
    derat[0] = DeratClass {
        ways,
        uses,
        ..DeratClass::EMPTY
    };
    PpeIssuePressure {
        derat,
        derat_source: Some(UnitId::new(1)),
        ..PpeIssuePressure::NONE
    }
}
