//! Which lookups of the data ERAT hit after the other PPE thread's entries
//! take ways of a class ([`DataErat::share`]).

use super::DataErat;
use cellgov_event::UnitId;
use cellgov_exec::DeratClass;
use cellgov_ps3_abi::hw::ppu_issue as k;

/// One step of a row.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// A lookup of 4 KB block `n`, and whether it hits.
    Look(u64, bool),
    /// The sibling's entries in one class: the class, its ways and its use
    /// count.
    Share(usize, u8, u32),
    /// The sibling's entries in one class after it invalidates some of
    /// them: the class, its ways and its drop count.
    Dropped(usize, u8, u32),
    /// [`Step::Share`] from the named sibling thread 1 or 2 in place of
    /// the unnamed one: the thread, the class, its ways and its use count.
    From(u64, usize, u8, u32),
}

#[test]
fn a_sibling_s_entries_take_ways_from_the_thread_s_least_recent_entries() {
    use Step::{Dropped, From, Look, Share};
    // Blocks 0, 32 and 64 are in class 0, block 1 in class 1. Each row: its
    // name and its steps. Rows are sorted by name.
    let rows: [(&str, &[Step]); 11] = [
        (
            "a change of the sibling thread reads no class as a lookup",
            &[
                Look(0, false),
                Look(32, false),
                From(1, 0, 2, 4),
                From(2, 0, 2, 9),
                From(1, 0, 2, 4),
                Look(0, true),
                Look(32, true),
                From(1, 0, 2, 5),
                Look(0, false),
            ],
        ),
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
            "a sibling entry that an invalidation drops frees its way first",
            &[
                Look(0, false),
                Look(32, false),
                Share(0, 1, 1),
                Dropped(0, 0, 1),
                Look(64, false),
                Look(32, true),
            ],
        ),
        (
            "a sibling entry that survives an invalidation stays the less recent",
            &[
                Look(0, false),
                Share(0, 2, 1),
                Look(0, false),
                Dropped(0, 1, 1),
                Look(32, false),
                Look(0, true),
            ],
        ),
        (
            "a sibling entry whose use count rose by 65536 takes a way",
            &[
                Look(0, false),
                Look(32, false),
                Share(0, 1, 65536),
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
            "a sibling that leaves a class keeps the order of the thread's two entries",
            &[
                Look(0, false),
                Look(32, false),
                Share(0, 0, 1),
                Look(64, false),
                Look(32, true),
                Look(0, false),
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
        let mut named = [[DeratClass::EMPTY; k::PPU_DERAT_CLASSES]; 2];
        for (i, &step) in steps.iter().enumerate() {
            match step {
                Look(block, hit) => {
                    let ea = block << 12;
                    assert_eq!(erat.translate(ea), hit, "{name}: step {i}, block {block}");
                }
                Share(class, ways, uses) => {
                    sibling[class].ways = ways;
                    sibling[class].uses = uses;
                    erat.share(&sibling, None);
                }
                Dropped(class, ways, drops) => {
                    sibling[class].ways = ways;
                    sibling[class].drops = drops;
                    erat.share(&sibling, None);
                }
                From(thread, class, ways, uses) => {
                    let entries = &mut named[thread as usize - 1];
                    entries[class].ways = ways;
                    entries[class].uses = uses;
                    erat.share(entries, Some(UnitId::new(thread)));
                }
            }
        }
    }
}

/// `ways` entries of the thread with use count `uses` and no drop.
fn class(ways: u8, uses: u32) -> DeratClass {
    DeratClass {
        ways,
        uses,
        drops: 0,
    }
}

#[test]
fn the_thread_publishes_its_entries_and_lookups_by_class() {
    let mut erat = DataErat::new();
    for block in [0, 32, 0, 1] {
        erat.translate(block << 12);
    }
    let published = erat.published();
    assert_eq!(published[0], class(2, 3));
    assert_eq!(published[1], class(1, 1));
    assert_eq!(published[2], DeratClass::EMPTY);
    // A sibling way is not the thread's entry.
    let sibling = std::array::from_fn(|c| class(u8::from(c == 0), u32::from(c == 0)));
    erat.share(&sibling, None);
    assert_eq!(erat.published()[0], class(1, 3));
}
