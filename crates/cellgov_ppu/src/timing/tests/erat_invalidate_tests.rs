//! Which lookups of the data ERAT hit after an `slbie`, `slbia`, `tlbie`
//! or `tlbiel` ([`DataErat::invalidate`]), and in which context
//! ([`DataErat::set_context`]).

use super::{Context, DataErat, Invalidation, Way};
use cellgov_exec::DeratClass;
use cellgov_ps3_abi::hw::ppu_issue as k;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_HV, MSR_IR, MSR_PR, MSR_SF};

/// The kernel's context in a segment of class 0.
const KERNEL: Context = Context {
    mode: MSR_SF | MSR_DR,
    segment_class: Some(false),
};
/// The kernel's context in a segment of class 1.
const KERNEL_C1: Context = Context {
    mode: MSR_SF | MSR_DR,
    segment_class: Some(true),
};
/// A problem-state context in a segment of class 0.
const PROBLEM: Context = Context {
    mode: MSR_SF | MSR_DR | MSR_PR,
    segment_class: Some(false),
};
/// The kernel's context in real mode.
const REAL: Context = Context {
    mode: MSR_SF,
    segment_class: Some(false),
};

/// One step of a row.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// The context of the lookups after it.
    In(Context),
    /// A lookup of 4 KB block `n`, and whether it hits.
    Look(u64, bool),
    /// An invalidation.
    Drop(Invalidation),
    /// The sibling's entries in one class: the class, its ways and its use
    /// count.
    Share(usize, u8, u32),
    /// The number of sibling ways in a class.
    Siblings(usize, usize),
}

#[test]
fn an_invalidation_drops_the_entries_it_names_and_a_lookup_hits_only_in_its_entry_s_msr_mode() {
    use Invalidation::{All, Class, SegmentClass, Thread};
    use Step::{Drop, In, Look, Share, Siblings};
    // Blocks 0, 32 and 64 are in class 0, block 1 in class 1 and block 31
    // in class 31. Each row: its name and its steps. Rows are sorted by
    // name.
    let rows: [(&str, &[Step]); 9] = [
        (
            "a lookup in another MSR mode misses and loads a second entry",
            &[
                In(KERNEL),
                Look(0, false),
                In(PROBLEM),
                Look(0, false),
                Look(0, true),
                In(KERNEL),
                Look(0, true),
            ],
        ),
        (
            "a lookup in another segment class of one MSR mode hits",
            &[In(KERNEL), Look(0, false), In(KERNEL_C1), Look(0, true)],
        ),
        (
            "a tlbie of a large page drops every entry",
            &[
                Look(0, false),
                Look(1, false),
                Share(0, 1, 1),
                Drop(All),
                Siblings(0, 0),
                Look(0, false),
                Look(1, false),
            ],
        ),
        (
            "a tlbie of a small page drops its class alone",
            &[
                Look(0, false),
                Look(32, false),
                Look(1, false),
                Drop(Class(0)),
                Look(1, true),
                Look(0, false),
                Look(32, false),
            ],
        ),
        (
            "an slbia drops an entry of the last class",
            &[In(KERNEL), Look(31, false), Drop(Thread), Look(31, false)],
        ),
        (
            "an slbia drops the thread's entries and keeps a sibling way",
            &[
                In(KERNEL),
                Look(0, false),
                In(REAL),
                Look(1, false),
                Share(0, 1, 1),
                Drop(Thread),
                Siblings(0, 1),
                Look(1, false),
                In(KERNEL),
                Look(0, false),
            ],
        ),
        (
            "an slbie drops the entries of its segment class alone",
            &[
                In(KERNEL),
                Look(0, false),
                In(KERNEL_C1),
                Look(1, false),
                In(REAL),
                Look(2, false),
                Drop(SegmentClass(true)),
                Look(2, true),
                In(KERNEL),
                Look(0, true),
                Look(1, false),
            ],
        ),
        (
            "the miss after an invalidation fills the empty way",
            &[
                Look(0, false),
                Look(32, false),
                Drop(Class(0)),
                Look(64, false),
                Look(0, false),
                Look(64, true),
            ],
        ),
        (
            "the miss after an slbie fills the way it emptied",
            &[
                In(KERNEL),
                Look(0, false),
                In(KERNEL_C1),
                Look(32, false),
                Drop(SegmentClass(true)),
                Look(64, false),
                In(KERNEL),
                Look(0, true),
            ],
        ),
    ];
    for (name, steps) in rows {
        let mut erat = DataErat::new();
        let mut sibling = [DeratClass::EMPTY; k::PPU_DERAT_CLASSES];
        for (i, &step) in steps.iter().enumerate() {
            match step {
                In(context) => erat.set_context(context),
                Look(block, hit) => {
                    let ea = block << 12;
                    assert_eq!(erat.translate(ea), hit, "{name}: step {i}, block {block}");
                }
                Drop(what) => erat.invalidate(what),
                Share(class, ways, uses) => {
                    sibling[class] = DeratClass {
                        ways,
                        uses,
                        ..DeratClass::EMPTY
                    };
                    erat.share(&sibling, None);
                }
                Siblings(class, n) => {
                    let got = erat.ways[class]
                        .iter()
                        .filter(|w| **w == Way::Sibling)
                        .count();
                    assert_eq!(got, n, "{name}: step {i}, class {class}");
                }
            }
        }
    }
}

#[test]
fn an_invalidation_counts_a_drop_only_of_each_class_that_loses_an_entry_of_the_thread() {
    let mut erat = DataErat::new();
    erat.translate(0);
    erat.translate(1 << 12);
    let sibling = std::array::from_fn(|c| DeratClass {
        ways: u8::from(c == 2),
        uses: u32::from(c == 2),
        drops: 0,
    });
    erat.share(&sibling, None);
    erat.invalidate(Invalidation::All);
    let published = erat.published();
    let dropped = DeratClass {
        ways: 0,
        uses: 1,
        drops: 1,
    };
    assert_eq!(published[0], dropped);
    assert_eq!(published[1], dropped);
    assert_eq!(published[2], DeratClass::EMPTY);
}

#[test]
fn an_entry_records_sf_dr_pr_and_hv_and_not_ir() {
    let base = MSR_SF | MSR_DR;
    for (name, msr, hits) in [
        ("hv", base | MSR_HV, false),
        ("ir", base | MSR_IR, true),
        ("pr", base | MSR_PR, false),
        ("sf", MSR_DR, false),
    ] {
        let mut erat = DataErat::new();
        erat.set_context(Context::new(base, Some(false)));
        erat.translate(0);
        erat.set_context(Context::new(msr, Some(false)));
        assert_eq!(erat.translate(0), hits, "{name}");
    }
}
