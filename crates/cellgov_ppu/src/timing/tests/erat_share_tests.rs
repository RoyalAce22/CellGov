//! Which lookups of the data ERAT hit after the other PPE thread's entries
//! take ways of a class ([`DataErat::share`]).

use super::DataErat;
use cellgov_exec::DeratClass;
use cellgov_ps3_abi::hw::ppu_issue as k;

/// One step of a row.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// A lookup of 4 KB block `n`, and whether it hits.
    Look(u64, bool),
    /// The sibling's entries in one class: the class, its ways and its use
    /// count.
    Share(usize, u8, u16),
}

#[test]
fn a_sibling_s_entries_take_ways_from_the_thread_s_least_recent_entries() {
    use Step::{Look, Share};
    // Blocks 0, 32 and 64 are in class 0, block 1 in class 1. Each row: its
    // name and its steps. Rows are sorted by name.
    let rows: [(&str, &[Step]); 6] = [
        (
            "a sibling entry in another class takes no way of this class",
            &[
                Look(0, false),
                Look(32, false),
                Share(1, 2, 1),
                Look(0, true),
                Look(32, true),
            ],
        ),
        (
            "a sibling entry leaves one way to the thread's most recent entry",
            &[
                Look(0, false),
                Look(32, false),
                Share(0, 1, 1),
                Look(32, true),
                Look(0, false),
            ],
        ),
        (
            "a sibling that leaves a class frees its way and keeps the thread's entry",
            &[
                Look(0, false),
                Look(32, false),
                Share(0, 1, 1),
                Share(0, 0, 2),
                Look(0, false),
                Look(32, true),
            ],
        ),
        (
            "a sibling whose ways fall without a lookup takes no way again",
            &[
                Share(0, 2, 2),
                Look(0, false),
                Share(0, 1, 2),
                Look(32, false),
                Look(0, true),
            ],
        ),
        (
            "a sibling's unchanged entry takes no way again",
            &[
                Look(0, false),
                Look(32, false),
                Share(0, 1, 1),
                Look(0, false),
                Look(32, false),
                Share(0, 1, 1),
                Look(0, true),
                Look(32, true),
            ],
        ),
        (
            "two sibling entries leave the thread no way",
            &[
                Look(0, false),
                Share(0, 2, 1),
                Look(0, false),
                Look(64, false),
            ],
        ),
    ];
    for (name, steps) in rows {
        let mut erat = DataErat::new();
        let mut sibling = [DeratClass::EMPTY; k::PPU_DERAT_CLASSES];
        for (i, &step) in steps.iter().enumerate() {
            match step {
                Look(block, hit) => {
                    let ea = block << 12;
                    assert_eq!(erat.translate(ea), hit, "{name}: step {i}, block {block}");
                }
                Share(class, ways, uses) => {
                    sibling[class] = DeratClass { ways, uses };
                    erat.share(&sibling);
                }
            }
        }
    }
}

#[test]
fn the_thread_publishes_its_entries_and_lookups_by_class() {
    let mut erat = DataErat::new();
    for block in [0, 32, 0, 1] {
        erat.translate(block << 12);
    }
    let published = erat.published();
    assert_eq!(published[0], DeratClass { ways: 2, uses: 3 });
    assert_eq!(published[1], DeratClass { ways: 1, uses: 1 });
    assert_eq!(published[2], DeratClass::EMPTY);
    // A sibling way is not the thread's entry.
    erat.share(&std::array::from_fn(|c| DeratClass {
        ways: u8::from(c == 0),
        uses: u16::from(c == 0),
    }));
    assert_eq!(erat.published()[0], DeratClass { ways: 1, uses: 3 });
}
