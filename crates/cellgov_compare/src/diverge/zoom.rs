//! Zoom-in lookup: locate a full-state snapshot at a specific step in
//! two zoom traces and diff register fields. A PPU snapshot is one
//! `PpuStateFull`; an SPU snapshot is an `SpuStateFull` and the eight
//! `SpuRegisters` records that follow it.

use std::fmt;

use cellgov_event::UnitId;
use cellgov_trace::{TraceReader, TraceRecord};

/// Result of a zoom-in lookup at a specific step index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZoomLookup {
    /// Both zoom traces contained a `PpuStateFull` at `step`.
    ///
    /// The snapshot carries every fingerprint input that
    /// `PpuStateHash` folds, so an empty `diffs` means the two states
    /// agree on all of them. If the hash stream diverged at this same
    /// step, that is a harness defect (snapshot/hash skew), not a
    /// guest divergence -- do not resume the scan past it.
    Found {
        /// Step index that was looked up.
        step: u64,
        /// PC on side A.
        a_pc: u64,
        /// PC on side B.
        b_pc: u64,
        /// Per-field diffs in the canonical order [`RegDiff::field`] lists.
        diffs: Vec<RegDiff>,
    },
    /// The target step was absent from one or both zoom traces.
    MissingStep {
        /// Step that was looked up.
        step: u64,
        /// Side A missing this step.
        a_missing: bool,
        /// Side B missing this step.
        b_missing: bool,
    },
    /// A zoom trace failed to decode before the target step was
    /// found. Distinct from [`MissingStep`](Self::MissingStep): the
    /// step may well be in the file, but the file is damaged --
    /// widening the window will not help.
    CorruptTrace {
        /// Decode error text from side A, if it failed.
        a_error: Option<String>,
        /// Decode error text from side B, if it failed.
        b_error: Option<String>,
    },
}

/// One register field that disagreed between two `PpuStateFull` snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegDiff {
    /// Canonical field name: `gpr0..gpr31`, `lr`, `ctr`, `xer`, `cr`,
    /// `resv_held` (0/1), `resv_line` (line address; emitted only when
    /// both sides hold a reservation), `fpscr`, `vrsave`, `fpr0..fpr31`,
    /// `vr0..vr31`, `vscr`, `supervisor` (the supervisor registers'
    /// digest, or for a thread with no supervisor registers the MSR bits
    /// FP and VXU that the thread set by use).
    pub field: &'static str,
    /// Value from side A.
    pub a: u128,
    /// Value from side B.
    pub b: u128,
}

const GPR_FIELD_NAMES: [&str; 32] = [
    "gpr0", "gpr1", "gpr2", "gpr3", "gpr4", "gpr5", "gpr6", "gpr7", "gpr8", "gpr9", "gpr10",
    "gpr11", "gpr12", "gpr13", "gpr14", "gpr15", "gpr16", "gpr17", "gpr18", "gpr19", "gpr20",
    "gpr21", "gpr22", "gpr23", "gpr24", "gpr25", "gpr26", "gpr27", "gpr28", "gpr29", "gpr30",
    "gpr31",
];

const FPR_FIELD_NAMES: [&str; 32] = [
    "fpr0", "fpr1", "fpr2", "fpr3", "fpr4", "fpr5", "fpr6", "fpr7", "fpr8", "fpr9", "fpr10",
    "fpr11", "fpr12", "fpr13", "fpr14", "fpr15", "fpr16", "fpr17", "fpr18", "fpr19", "fpr20",
    "fpr21", "fpr22", "fpr23", "fpr24", "fpr25", "fpr26", "fpr27", "fpr28", "fpr29", "fpr30",
    "fpr31",
];

const VR_FIELD_NAMES: [&str; 32] = [
    "vr0", "vr1", "vr2", "vr3", "vr4", "vr5", "vr6", "vr7", "vr8", "vr9", "vr10", "vr11", "vr12",
    "vr13", "vr14", "vr15", "vr16", "vr17", "vr18", "vr19", "vr20", "vr21", "vr22", "vr23", "vr24",
    "vr25", "vr26", "vr27", "vr28", "vr29", "vr30", "vr31",
];

/// Push a diff for each position where `a` and `b` disagree.
fn push_bank_diffs<T: Copy + PartialEq + Into<u128>>(
    diffs: &mut Vec<RegDiff>,
    names: &[&'static str; 32],
    a: &[T; 32],
    b: &[T; 32],
) {
    for (field, (&av, &bv)) in names.iter().zip(a.iter().zip(b.iter())) {
        if av != bv {
            diffs.push(RegDiff {
                field,
                a: av.into(),
                b: bv.into(),
            });
        }
    }
}

/// Look up the `PpuStateFull` snapshot at `step` in both zoom traces and diff each field.
///
/// O(n) linear scan of each zoom stream.
pub fn zoom_lookup(a_zoom: &[u8], b_zoom: &[u8], step: u64) -> ZoomLookup {
    let (a, b) = match (find_full_at(a_zoom, step), find_full_at(b_zoom, step)) {
        (Ok(a), Ok(b)) => (a, b),
        (a, b) => {
            return ZoomLookup::CorruptTrace {
                a_error: a.err().map(|e| e.to_string()),
                b_error: b.err().map(|e| e.to_string()),
            }
        }
    };
    let (Some(a), Some(b)) = (a, b) else {
        return ZoomLookup::MissingStep {
            step,
            a_missing: a.is_none(),
            b_missing: b.is_none(),
        };
    };
    let mut diffs: Vec<RegDiff> = Vec::new();
    push_bank_diffs(&mut diffs, &GPR_FIELD_NAMES, &a.gpr, &b.gpr);
    for (field, av, bv) in [
        ("lr", a.lr, b.lr),
        ("ctr", a.ctr, b.ctr),
        ("xer", a.xer, b.xer),
        ("cr", u64::from(a.cr), u64::from(b.cr)),
    ] {
        if av != bv {
            diffs.push(RegDiff {
                field,
                a: av.into(),
                b: bv.into(),
            });
        }
    }
    match (a.reservation_line, b.reservation_line) {
        (None, None) => {}
        (Some(al), Some(bl)) => {
            if al != bl {
                diffs.push(RegDiff {
                    field: "resv_line",
                    a: al.into(),
                    b: bl.into(),
                });
            }
        }
        (a_line, b_line) => diffs.push(RegDiff {
            field: "resv_held",
            a: u128::from(a_line.is_some()),
            b: u128::from(b_line.is_some()),
        }),
    }
    for (field, av, bv) in [("fpscr", a.fpscr, b.fpscr), ("vrsave", a.vrsave, b.vrsave)] {
        if av != bv {
            diffs.push(RegDiff {
                field,
                a: av.into(),
                b: bv.into(),
            });
        }
    }
    push_bank_diffs(&mut diffs, &FPR_FIELD_NAMES, &a.fpr, &b.fpr);
    push_bank_diffs(&mut diffs, &VR_FIELD_NAMES, &a.vr, &b.vr);
    if a.vscr != b.vscr {
        diffs.push(RegDiff {
            field: "vscr",
            a: a.vscr.into(),
            b: b.vscr.into(),
        });
    }
    if a.supervisor != b.supervisor {
        diffs.push(RegDiff {
            field: "supervisor",
            a: a.supervisor.into(),
            b: b.supervisor.into(),
        });
    }
    ZoomLookup::Found {
        step,
        a_pc: a.pc,
        b_pc: b.pc,
        diffs,
    }
}

#[derive(Debug, Clone, Copy)]
struct FullSnapshot {
    pc: u64,
    gpr: [u64; 32],
    lr: u64,
    ctr: u64,
    xer: u64,
    cr: u32,
    reservation_line: Option<u64>,
    fpscr: u32,
    vrsave: u32,
    fpr: [u64; 32],
    vr: [u128; 32],
    vscr: u32,
    supervisor: u64,
}

fn find_full_at(
    zoom_bytes: &[u8],
    target_step: u64,
) -> Result<Option<FullSnapshot>, cellgov_trace::DecodeError> {
    for r in TraceReader::new(zoom_bytes) {
        if let TraceRecord::PpuStateFull {
            step,
            pc,
            gpr,
            lr,
            ctr,
            xer,
            cr,
            reservation_line,
            fpscr,
            vrsave,
            fpr,
            vr,
            vscr,
            supervisor,
        } = r?
        {
            if step == target_step {
                return Ok(Some(FullSnapshot {
                    pc,
                    gpr,
                    lr,
                    ctr,
                    xer,
                    cr,
                    reservation_line,
                    fpscr,
                    vrsave,
                    fpr,
                    vr,
                    vscr,
                    supervisor,
                }));
            }
        }
    }
    Ok(None)
}

/// Result of an SPU zoom-in lookup at one unit's step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpuZoomLookup {
    /// Both zoom traces held the unit's snapshot at `step`.
    ///
    /// The snapshot carries every lane `SpuStateHash` folds, so an empty
    /// `diffs` means the two states agree on all of them.
    Found {
        /// Unit that was looked up.
        unit: UnitId,
        /// Step that was looked up.
        step: u64,
        /// PC on side A.
        a_pc: u64,
        /// PC on side B.
        b_pc: u64,
        /// The fields that differ, registers first in number order.
        diffs: Vec<SpuRegDiff>,
    },
    /// The unit's step was absent from one or both zoom traces.
    MissingStep {
        /// Unit that was looked up.
        unit: UnitId,
        /// Step that was looked up.
        step: u64,
        /// Side A missing this step.
        a_missing: bool,
        /// Side B missing this step.
        b_missing: bool,
    },
    /// A zoom trace failed to decode, or held the snapshot's header
    /// without all eight register records.
    CorruptTrace {
        /// Failure on side A, if it failed.
        a_error: Option<String>,
        /// Failure on side B, if it failed.
        b_error: Option<String>,
    },
}

/// One field of an SPU full-state snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpuField {
    /// Register `n`.
    Reg(u8),
    /// Floating-point status and control register.
    Fpscr,
    /// Local storage limit register.
    Lslr,
    /// Interrupt-enable state, 0 or 1.
    InterruptsEnabled,
    /// State save and restore register 0.
    Srr0,
    /// Whether a reservation is held, 0 or 1.
    ReservationHeld,
    /// The reserved line address, compared only when both sides hold one.
    ReservationLine,
}

impl fmt::Display for SpuField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reg(n) => write!(f, "r{n}"),
            Self::Fpscr => f.write_str("fpscr"),
            Self::Lslr => f.write_str("lslr"),
            Self::InterruptsEnabled => f.write_str("ie"),
            Self::Srr0 => f.write_str("srr0"),
            Self::ReservationHeld => f.write_str("resv_held"),
            Self::ReservationLine => f.write_str("resv_line"),
        }
    }
}

/// One SPU field that disagreed, with each side's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpuRegDiff {
    /// The field.
    pub field: SpuField,
    /// Value from side A.
    pub a: u128,
    /// Value from side B.
    pub b: u128,
}

/// Look up `unit`'s snapshot at `step` in both zoom traces and diff each
/// field.
///
/// O(n) linear scan of each zoom stream.
pub fn spu_zoom_lookup(a_zoom: &[u8], b_zoom: &[u8], unit: UnitId, step: u64) -> SpuZoomLookup {
    let (a, b) = match (
        find_spu_full_at(a_zoom, unit, step),
        find_spu_full_at(b_zoom, unit, step),
    ) {
        (Ok(a), Ok(b)) => (a, b),
        (a, b) => {
            return SpuZoomLookup::CorruptTrace {
                a_error: a.err(),
                b_error: b.err(),
            }
        }
    };
    let (Some(a), Some(b)) = (&a, &b) else {
        return SpuZoomLookup::MissingStep {
            unit,
            step,
            a_missing: a.is_none(),
            b_missing: b.is_none(),
        };
    };
    let mut diffs: Vec<SpuRegDiff> = (0u8..128)
        .zip(a.regs.iter().zip(b.regs.iter()))
        .filter(|(_, (av, bv))| av != bv)
        .map(|(n, (av, bv))| SpuRegDiff {
            field: SpuField::Reg(n),
            a: *av,
            b: *bv,
        })
        .collect();
    for (field, av, bv) in [
        (SpuField::Fpscr, a.fpscr, b.fpscr),
        (SpuField::Lslr, a.lslr.into(), b.lslr.into()),
        (
            SpuField::InterruptsEnabled,
            u128::from(a.interrupts_enabled),
            u128::from(b.interrupts_enabled),
        ),
        (SpuField::Srr0, a.srr0.into(), b.srr0.into()),
    ] {
        if av != bv {
            diffs.push(SpuRegDiff {
                field,
                a: av,
                b: bv,
            });
        }
    }
    match (a.reservation_line, b.reservation_line) {
        (None, None) => {}
        (Some(al), Some(bl)) => {
            if al != bl {
                diffs.push(SpuRegDiff {
                    field: SpuField::ReservationLine,
                    a: al.into(),
                    b: bl.into(),
                });
            }
        }
        (a_line, b_line) => diffs.push(SpuRegDiff {
            field: SpuField::ReservationHeld,
            a: u128::from(a_line.is_some()),
            b: u128::from(b_line.is_some()),
        }),
    }
    SpuZoomLookup::Found {
        unit,
        step,
        a_pc: a.pc,
        b_pc: b.pc,
        diffs,
    }
}

/// An SPU snapshot rebuilt from its records.
struct SpuSnapshot {
    pc: u64,
    regs: [u128; 128],
    fpscr: u128,
    lslr: u32,
    interrupts_enabled: bool,
    srr0: u32,
    reservation_line: Option<u64>,
}

/// The snapshot of `unit` at `target_step`, or `None` when the trace
/// holds none.
///
/// # Errors
///
/// The decode failure's text, or a note that the header lacks one of
/// its register records.
fn find_spu_full_at(
    zoom_bytes: &[u8],
    unit: UnitId,
    target_step: u64,
) -> Result<Option<SpuSnapshot>, String> {
    let mut records = TraceReader::new(zoom_bytes);
    while let Some(record) = records.next() {
        let TraceRecord::SpuStateFull {
            unit: u,
            step,
            pc,
            fpscr,
            lslr,
            interrupts_enabled,
            srr0,
            reservation_line,
        } = record.map_err(|e| e.to_string())?
        else {
            continue;
        };
        if u != unit || step != target_step {
            continue;
        }
        let mut regs = [0u128; 128];
        for block in 0..8u8 {
            match records.next() {
                Some(Ok(TraceRecord::SpuRegisters {
                    unit: ru,
                    step: rs,
                    first,
                    regs: chunk,
                })) if ru == unit && rs == step && first == block * 16 => {
                    let at = usize::from(first);
                    regs[at..at + 16].copy_from_slice(&chunk);
                }
                Some(Err(e)) => return Err(e.to_string()),
                _ => {
                    return Err(format!(
                        "the snapshot of unit {} at step {step} lacks the registers from r{}",
                        unit.raw(),
                        block * 16
                    ))
                }
            }
        }
        return Ok(Some(SpuSnapshot {
            pc,
            regs,
            fpscr,
            lslr,
            interrupts_enabled,
            srr0,
            reservation_line,
        }));
    }
    Ok(None)
}

#[cfg(test)]
#[path = "tests/zoom_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/spu_zoom_tests.rs"]
mod spu_tests;
