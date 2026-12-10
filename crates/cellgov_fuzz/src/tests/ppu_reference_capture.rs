//! The converter from a table-probe console capture to PPU reference
//! vector sets: one set per unit, each vector one captured case.
//!
//! A vector starts from the state the case loads, with the FPSCR as the
//! probe routine's `mtfsf 0xFF` leaves it. Its expected end takes
//! each recorded slot, CR, XER and FPSCR from the capture, and every
//! other GPR at its start value: the case's words write only the
//! registers the case records. LR, CTR and VRSAVE end at their start
//! values. The exception is one the words change: the case's last word
//! reads it back into a recorded GPR, and that read is its end value. A
//! case of a floating-point unit also expects the FPR bank: each recorded
//! FPR has the console's value, and every other FPR keeps its start value.
//! A case of a vector unit expects the VR bank the same way. A vector
//! starts from the VSCR a new thread starts with. The probe routine loads
//! no VSCR, so the converter skips a case whose recorded end moves under
//! another start VSCR. A case that writes the VSCR ends at the value that
//! its last word, an `mfvscr`, reads back.
//!
//! A vector's data is the first [`DATA_BYTES`] bytes of the case's memory
//! buffer, at [`MEMORY_BASE`]. Its expected data takes each recorded
//! doubleword from the capture. Every other byte keeps its start value.
//!
//! CellGov runs each case for three checks:
//!
//! - its recorded result reads no register the routine keeps;
//! - its words write no GPR, FPR, VR or data byte the case leaves unrecorded;
//! - its words change no LR, CTR or VRSAVE they do not read back.
//!
//! The converter also skips each case of these kinds:
//!
//! - its words branch;
//! - it records memory past the data;
//! - its words store and it leaves a data doubleword unrecorded.
//!
//! A probe whose console run ended the process gives no vector. The
//! exception is a one-case probe of a floating-point load or store: its
//! vector expects a fault stop and nothing else.
//!
//! No expected value comes from CellGov, and none from host floating-point
//! arithmetic.

#![deny(clippy::float_arithmetic)]

use std::collections::{BTreeMap, BTreeSet};

use cellgov_ppu::differential::{execute_state_in, PpuStateSnapshot};
use cellgov_ppu::instruction::PpuInstruction as I;
use cellgov_testkit::console_cases::{capture, reference_profile, table, Capture, Case, Reg, Run};

use super::floor::{features, floor};
use super::fp::FP_UNITS;
use super::multiple::ended_case_vector;
use super::vmx::{VMX_MEMORY_UNITS, VMX_UNITS};
use super::vmx_float::VMX_FLOAT_UNITS;
use super::vmx_int::VMX_INT_UNITS;
use crate::ppu_reference::{
    word_unit, PpuReferenceInputState, PpuReferenceObservation, PpuReferenceProvenance,
    PpuReferenceSet, PpuReferenceState, PpuReferenceStateBase, PpuReferenceStop, PpuReferenceUnit,
    PpuReferenceVector, ReferenceField, MAX_PPU_REFERENCE_VECTORS,
    PPU_REFERENCE_SET_SCHEMA_VERSION,
};

/// The address of the data bytes every reference vector names.
pub(super) const MEMORY_BASE: u64 = 0x1000_0000;

/// The count of data bytes each vector names. A case with no memory buffer
/// names 16 zero bytes, and its words neither read nor write them.
pub(super) const DATA_BYTES: usize = 16;

/// The VSCR a new PPU thread starts with: NJ set.
pub(super) const ENTRY_VSCR: u32 = 0x0001_0000;

/// The GPRs the probe routine keeps for itself: r0 is its scratch, r11
/// and r12 its data and result pointers.
const ROUTINE_GPRS: [usize; 3] = [0, 11, 12];

/// The units this converter fills: the fixed-point instructions, the
/// condition-register logical instructions and moves, then the
/// special-purpose register moves.
pub(super) const UNITS: [&str; 85] = [
    "add", "addc", "adde", "addic", "addic.", "addis", "addme", "addze", "and", "andc", "andi.",
    "andis.", "cmp", "cmpi", "cmpl", "cmpli", "cntlzd", "cntlzw", "divd", "divdu", "divw", "divwu",
    "eqv", "extsb", "extsh", "extsw", "mulhd", "mulhdu", "mulhw", "mulhwu", "mulld", "mulli",
    "mullw", "nand", "neg", "nor", "or", "orc", "ori", "oris", "rldcl", "rldcr", "rldic", "rldicl",
    "rldicr", "rldimi", "rlwimi", "rlwinm", "rlwnm", "sld", "slw", "srad", "sradi", "sraw",
    "srawi", "srd", "srw", "subf", "subfc", "subfe", "subfic", "subfme", "subfze", "td", "tdi",
    "tw", "twi", "xor", "xori", "xoris", "crand", "crandc", "creqv", "crnand", "crnor", "cror",
    "crorc", "crxor", "mcrf", "mfcr", "mfocrf", "mtcrf", "mtocrf", "mfspr", "mtspr",
];

/// The integer and floating-point loads and stores this converter fills.
pub(super) const MEMORY_UNITS: [&str; 62] = [
    "lbz", "lbzu", "lbzux", "lbzx", "lhz", "lhzu", "lhzux", "lhzx", "lha", "lhau", "lhaux", "lhax",
    "lwz", "lwzu", "lwzux", "lwzx", "lwa", "lwaux", "lwax", "ld", "ldu", "ldux", "ldx", "lhbrx",
    "lwbrx", "ldbrx", "stb", "stbu", "stbux", "stbx", "sth", "sthu", "sthux", "sthx", "stw",
    "stwu", "stwux", "stwx", "std", "stdu", "stdux", "stdx", "sthbrx", "stwbrx", "sdbrx", "lfs",
    "lfsu", "lfsux", "lfsx", "lfd", "lfdu", "lfdux", "lfdx", "stfs", "stfsu", "stfsux", "stfsx",
    "stfd", "stfdu", "stfdux", "stfdx", "stfiwx",
];

/// Whether a load or store unit moves a floating-point register.
pub(super) fn is_float_access(unit: &str) -> bool {
    unit.starts_with("lf") || unit.starts_with("stf")
}

/// The probes whose cases fill a facility, never an instruction unit.
pub(super) const FACILITY_PROBES: [&str; 2] = ["ppu_fpscr_rules", "ppu_vscr_rules"];

/// The documented units whose sets also take the converted cases: the
/// console settles the form the document leaves undefined.
pub(super) const FED_UNITS: [&str; 1] = ["lswx"];

/// Every unit the converter writes a file for.
pub(super) fn units() -> impl Iterator<Item = &'static str> {
    UNITS.into_iter().chain(MEMORY_UNITS)
}

/// Whether a load or store unit writes memory.
pub(super) fn is_store(unit: &str) -> bool {
    unit.starts_with("st") || unit == "sdbrx"
}

/// The units whose words move the PC somewhere other than the next word.
/// The converter runs a case's words one after another, so it skips a
/// case that holds one.
const FLOW_UNITS: [&str; 5] = ["b", "bc", "bclr", "bcctr", "sc"];

/// Why the converter left a captured case out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Skip {
    /// The case's unit is not one this converter fills.
    OtherUnit,
    /// The case records memory past the vector's data.
    Memory,
    /// The two console runs disagree.
    Varies,
    /// CellGov refuses one of the words.
    Refused,
    /// The result depends on a register the routine keeps for itself.
    ReadsRoutineRegister,
    /// The words can write a GPR, FPR, VR, data doubleword or VSCR the case
    /// does not record.
    WritesUnrecorded,
    /// The result or the end VSCR depends on the VSCR an earlier case left:
    /// the probe routine loads none.
    UnloadedVscr,
    /// The console run ended the process, so the capture did not complete.
    Ended,
    /// A word of the case moves the PC somewhere other than the next word.
    Flow,
}

/// What the converter made of every committed capture.
#[derive(Debug, Default)]
pub(super) struct Conversion {
    /// Each unit's candidate vectors, in probe and case order.
    pub(super) candidates: BTreeMap<String, Vec<PpuReferenceVector>>,
    /// How many cases each reason left out.
    pub(super) skipped: BTreeMap<Skip, usize>,
}

/// Every PPU probe with a case table and a committed capture under the
/// reference profile, in name order, except the [`FACILITY_PROBES`].
///
/// The test process lists the suite once and keeps the list.
pub(super) fn captured_probes() -> Vec<String> {
    static PROBES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    PROBES
        .get_or_init(|| {
            let suite = cellgov_micro_suite::micro_suite!();
            suite
                .microtests()
                .expect("the microtest suite lists")
                .into_iter()
                .filter(|entry| {
                    entry.id.starts_with("ppu_")
                        && !FACILITY_PROBES.contains(&entry.id.as_str())
                        && entry.dir.join("cases.tsv").is_file()
                        && suite
                            .reference_capture(&entry.id, "cgov_frame.bin")
                            .expect("the microtest is in the suite")
                            .is_some_and(|frame| frame.is_file())
                })
                .map(|entry| entry.id)
                .collect()
        })
        .clone()
}

/// Whether any probe has a capture under the reference profile.
///
/// The committed reference files are converted from the captures. A test that rebuilds them has
/// nothing to rebuild them from when no probe has a capture.
///
/// # Panics
///
/// Panics if no probe is listed but a probe with a case table has a capture directory under the
/// reference profile. A `false` result means that nothing is captured under the profile.
pub(super) fn reference_has_captures() -> bool {
    if !captured_probes().is_empty() {
        return true;
    }
    let reference = reference_profile();
    let suite = cellgov_micro_suite::micro_suite!();
    for entry in suite.microtests().expect("the microtest suite lists") {
        let probe = entry.id.starts_with("ppu_")
            && !FACILITY_PROBES.contains(&entry.id.as_str())
            && entry.dir.join("cases.tsv").is_file();
        assert!(
            !(probe && entry.capture_dir(&reference).is_dir()),
            "{}: a capture directory under the reference profile {reference}, and no probe listed",
            entry.id
        );
    }
    false
}

/// The console fields of a capture's `provenance.json`.
pub(super) struct CaptureSource {
    pub(super) device: String,
    pub(super) environment: String,
    pub(super) frame_sha256: String,
}

pub(super) fn capture_source(probe: &str) -> CaptureSource {
    let path = cellgov_micro_suite::reference_capture!(probe, "provenance.json")
        .unwrap_or_else(|| panic!("{probe}: no capture under the reference profile"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let field = |v: &serde_json::Value, name: &str| {
        v.as_str()
            .unwrap_or_else(|| panic!("{}: no {name}", path.display()))
            .to_owned()
    };
    CaptureSource {
        device: field(&p["console"]["model"], "console.model"),
        environment: format!(
            "firmware {}, {}, PPU thread",
            field(&p["console"]["firmware"], "console.firmware"),
            field(&p["console"]["cfw"], "console.cfw"),
        ),
        frame_sha256: field(&p["frame"]["sha256"], "frame.sha256"),
    }
}

/// The instruction mnemonic of a word's unit, or `None` for a word in a
/// group unit or with no generation recipe.
///
/// The test process decodes each distinct word once and keeps its answer:
/// a sweep repeats a few words over many cases.
fn word_mnemonic(word: u32) -> Option<String> {
    static KNOWN: std::sync::Mutex<BTreeMap<u32, Option<String>>> =
        std::sync::Mutex::new(BTreeMap::new());
    let mut known = KNOWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    known
        .entry(word)
        .or_insert_with(|| match word_unit(word)? {
            PpuReferenceUnit::Instruction { mnemonic } => Some(mnemonic),
            _ => None,
        })
        .clone()
}

/// The units a case covers, in word order, each once.
///
/// A case with a word of a load or store unit covers those units alone:
/// its other words only place an address or read one back. Any other
/// case covers each unit of [`UNITS`] one of its words belongs to.
fn case_units(case: &Case) -> Vec<String> {
    let mnemonics: Vec<String> = case
        .words
        .iter()
        .filter_map(|&w| word_mnemonic(w))
        .collect();
    let memory = |m: &str| {
        MEMORY_UNITS.contains(&m) || FED_UNITS.contains(&m) || VMX_MEMORY_UNITS.contains(&m)
    };
    let any_memory = mnemonics.iter().any(|m| memory(m));
    let mut units: Vec<String> = Vec::new();
    for mnemonic in mnemonics {
        let m = mnemonic.as_str();
        let listed = if any_memory {
            memory(m)
        } else {
            UNITS.contains(&m)
                || FP_UNITS.contains(&m)
                || VMX_UNITS.contains(&m)
                || VMX_INT_UNITS.contains(&m)
                || VMX_FLOAT_UNITS.contains(&m)
        };
        if listed && !units.contains(&mnemonic) {
            units.push(mnemonic);
        }
    }
    units
}

/// The case's data: the first [`DATA_BYTES`] bytes of its memory buffer,
/// or zeros.
fn data(case: &Case) -> Vec<u8> {
    case.mem
        .as_ref()
        .map_or_else(|| vec![0; DATA_BYTES], |m| m[..DATA_BYTES].to_vec())
}

/// The doubleword offsets of the data the case records.
fn recorded_data(case: &Case) -> Vec<usize> {
    case.record
        .iter()
        .filter_map(|r| match *r {
            Reg::Mem(off) => Some(usize::from(off)),
            _ => None,
        })
        .collect()
}

/// Whether a word of the case moves the PC somewhere other than the next
/// word.
fn has_flow(case: &Case) -> bool {
    case.words
        .iter()
        .filter_map(|&w| word_mnemonic(w))
        .any(|m| FLOW_UNITS.contains(&m.as_str()))
}

/// A special-purpose register a case may move a value to and read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spr {
    Lr,
    Ctr,
    Vrsave,
}

impl Spr {
    const ALL: [Self; 3] = [Self::Lr, Self::Ctr, Self::Vrsave];

    fn of(self, s: &PpuStateSnapshot) -> u64 {
        match self {
            Self::Lr => s.lr,
            Self::Ctr => s.ctr,
            Self::Vrsave => u64::from(s.vrsave),
        }
    }

    /// The GPR a word moves this register into, when it is that move.
    fn read_into(self, word: u32) -> Option<u8> {
        match (self, cellgov_ppu::decode::decode(word).ok()?) {
            (Self::Lr, I::Mflr { rt })
            | (Self::Ctr, I::Mfctr { rt })
            | (Self::Vrsave, I::Mfvrsave { rt }) => Some(rt),
            _ => None,
        }
    }
}

/// The console's value of each special-purpose register the case's words
/// change, read from the GPR its last word moves it into. `None` when the
/// words change one that no recorded read gives back.
fn spr_readbacks(
    case: &Case,
    start: &PpuStateSnapshot,
    end: &PpuStateSnapshot,
    run: &Run,
) -> Option<Vec<(Spr, u64)>> {
    let last = *case.words.last()?;
    let mut out = Vec::new();
    for spr in Spr::ALL {
        if spr.of(start) == spr.of(end) {
            continue;
        }
        let rt = spr.read_into(last)?;
        let slot = case
            .slots()
            .into_iter()
            .find_map(|(r, slot)| (r == Reg::Gpr(rt)).then_some(slot))?;
        out.push((spr, run.slots[slot]));
    }
    Some(out)
}

/// CellGov's state and data after the case's words from `start`.
fn cellgov_end(case: &Case, start: &PpuStateSnapshot) -> Option<(PpuStateSnapshot, Vec<u8>)> {
    let mut s = start.clone();
    let mut bytes = data(case);
    for &w in &case.words {
        (s, bytes) = execute_state_in(w, &s, MEMORY_BASE, bytes).ok()?;
    }
    Some((s, bytes))
}

/// The big-endian doubleword at `off` of `bytes`.
fn doubleword(bytes: &[u8], off: usize) -> u64 {
    u64::from_be_bytes(bytes[off..off + 8].try_into().expect("8 bytes"))
}

/// The recorded components of an end: each recorded GPR, FPR, VR and data
/// doubleword, a VR as its two doublewords, then CR, XER and the FPSCR.
fn recorded(case: &Case, (s, bytes): &(PpuStateSnapshot, Vec<u8>)) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    for &r in &case.record {
        match r {
            Reg::Gpr(n) => out.push(s.gpr[usize::from(n)]),
            Reg::Fpr(n) => out.push(s.fpr[usize::from(n)]),
            Reg::Vr(n) => {
                let v = s.vr[usize::from(n)];
                out.extend([(v >> 64) as u64, v as u64]);
            }
            Reg::Mem(off) => out.push(doubleword(bytes, usize::from(off))),
        }
    }
    out.extend([u64::from(s.cr), s.xer, u64::from(s.fpscr)]);
    out
}

/// Whether the case covers a floating-point unit, so its vector expects
/// the whole FPR bank.
fn floating(case: &Case) -> bool {
    case_units(case)
        .iter()
        .any(|u| FP_UNITS.contains(&u.as_str()) || is_float_access(u))
}

/// Whether the case covers a vector unit, so its vector expects the whole
/// VR bank.
fn vector_case(case: &Case) -> bool {
    case_units(case).iter().any(|u| {
        let u = u.as_str();
        VMX_UNITS.contains(&u)
            || VMX_MEMORY_UNITS.contains(&u)
            || VMX_INT_UNITS.contains(&u)
            || VMX_FLOAT_UNITS.contains(&u)
    })
}

/// [AltiVec-PEM p:2-5 s:2.3.2] VSCR bit 31 is SAT, the saturation bit.
pub(super) const SAT: u32 = 0x0000_0001;
/// [AltiVec-PEM p:2-5 s:2.3.2] VSCR bit 15 is NJ, the non-Java mode bit.
pub(super) const NJ: u32 = 0x0001_0000;

/// The VSCRs besides [`ENTRY_VSCR`] that an earlier case can leave: each
/// combination of NJ and SAT.
const OTHER_VSCRS: [u32; 3] = [0, SAT, NJ | SAT];

/// The VSCR a case ends with on the console, or why the vector cannot
/// give it.
///
/// The probe routine loads no VSCR, so a case starts from the VSCR the
/// case before it left. A vector starts from [`ENTRY_VSCR`], so the
/// function refuses a case whose recorded end moves under another start
/// VSCR. A case whose words leave the VSCR alone ends at its start.
///
/// A case whose words write the VSCR ends at the value that its last word
/// reads back. That word is an `mfvscr` into a recorded VR. The function
/// also refuses a case with a word that writes the VSCR before any
/// `mtvscr`.
fn vscr_end(
    case: &Case,
    start: &PpuStateSnapshot,
    end: &(PpuStateSnapshot, Vec<u8>),
    run: &Run,
) -> Result<u32, Skip> {
    for vscr in OTHER_VSCRS {
        let moved = cellgov_end(
            case,
            &PpuStateSnapshot {
                vscr,
                ..start.clone()
            },
        )
        .ok_or(Skip::UnloadedVscr)?;
        if recorded(case, &moved) != recorded(case, end) {
            return Err(Skip::UnloadedVscr);
        }
    }
    if !writes_vscr(case, start)? {
        return Ok(start.vscr);
    }
    let last = cellgov_ppu::decode::decode(*case.words.last().ok_or(Skip::WritesUnrecorded)?);
    let Ok(I::Mfvscr { vt }) = last else {
        return Err(Skip::WritesUnrecorded);
    };
    let slot = case
        .slots()
        .into_iter()
        .find_map(|(r, slot)| (r == Reg::Vr(vt)).then_some(slot))
        .ok_or(Skip::WritesUnrecorded)?;
    // [AltiVec-PEM p:6-23 s:6.2] mfvscr places the VSCR in the low word of
    // vD and clears the rest.
    Ok(run.slots[slot + 1] as u32)
}

/// Whether the case's words write the VSCR, or
/// [`Skip::UnloadedVscr`] when one writes it before any `mtvscr`.
fn writes_vscr(case: &Case, start: &PpuStateSnapshot) -> Result<bool, Skip> {
    let mut s = start.clone();
    let mut bytes = data(case);
    let mut loaded = false;
    for &w in &case.words {
        let before = s.vscr;
        (s, bytes) = execute_state_in(w, &s, MEMORY_BASE, bytes).map_err(|_| Skip::Refused)?;
        if matches!(cellgov_ppu::decode::decode(w), Ok(I::Mtvscr { .. })) {
            loaded = true;
        } else if s.vscr != before && !loaded {
            return Err(Skip::UnloadedVscr);
        }
    }
    Ok(loaded || s.vscr != start.vscr)
}

/// `start` with every routine register set to a value no case loads.
///
/// The routine registers are its GPRs, and LR, CTR and VRSAVE. The
/// console holds these three at values of its own when the words start.
fn perturbed(start: &PpuStateSnapshot) -> PpuStateSnapshot {
    let mut s = start.clone();
    for n in ROUTINE_GPRS {
        s.gpr[n] = 0xa5a5_0000_0000_0000 | n as u64;
    }
    s.lr = 0xa5a5_0000_0000_0108;
    s.ctr = 0xa5a5_0000_0000_0109;
    s.vrsave = 0xa5a5_0100;
    s
}

/// The expected GPR bank: the start values, with each recorded GPR the
/// console's.
fn expected_gprs(case: &Case, start: &PpuStateSnapshot, run: &Run) -> Vec<u64> {
    let mut gpr = start.gpr.to_vec();
    for (r, slot) in case.slots() {
        if let Reg::Gpr(n) = r {
            gpr[usize::from(n)] = run.slots[slot];
        }
    }
    gpr
}

/// The expected FPR bank: the start values, with each recorded FPR set to
/// the console's value.
fn expected_fprs(case: &Case, start: &PpuStateSnapshot, run: &Run) -> Vec<u64> {
    let mut fpr = start.fpr.to_vec();
    for (r, slot) in case.slots() {
        if let Reg::Fpr(n) = r {
            fpr[usize::from(n)] = run.slots[slot];
        }
    }
    fpr
}

/// The expected data: the start bytes, with each recorded doubleword set
/// to the console's value.
fn expected_data(case: &Case, run: &Run) -> Vec<u8> {
    let mut bytes = data(case);
    for (r, slot) in case.slots() {
        if let Reg::Mem(off) = r {
            let off = usize::from(off);
            bytes[off..off + 8].copy_from_slice(&run.slots[slot].to_be_bytes());
        }
    }
    bytes
}

/// The expected VR bank: the start values, with each recorded VR set to
/// the console's value.
fn expected_vrs(case: &Case, start: &PpuStateSnapshot, run: &Run) -> Vec<String> {
    let mut vr = start.vr;
    for (r, slot) in case.slots() {
        if let Reg::Vr(n) = r {
            vr[usize::from(n)] =
                u128::from(run.slots[slot]) << 64 | u128::from(run.slots[slot + 1]);
        }
    }
    vr.iter().map(|v| format!("{v:032x}")).collect()
}

/// Whether CellGov's end leaves every unrecorded GPR, FPR, VR and data
/// byte at its start value.
fn writes_only_recorded(
    case: &Case,
    start: &PpuStateSnapshot,
    (end, bytes): &(PpuStateSnapshot, Vec<u8>),
) -> bool {
    let recorded = recorded_data(case);
    let in_record = |i: usize| recorded.iter().any(|&off| (off..off + 8).contains(&i));
    (0..start.gpr.len())
        .all(|n| start.gpr[n] == end.gpr[n] || case.record.contains(&Reg::Gpr(n as u8)))
        && (0..start.fpr.len())
            .all(|n| start.fpr[n] == end.fpr[n] || case.record.contains(&Reg::Fpr(n as u8)))
        && (0..start.vr.len())
            .all(|n| start.vr[n] == end.vr[n] || case.record.contains(&Reg::Vr(n as u8)))
        && data(case)
            .iter()
            .zip(bytes)
            .enumerate()
            .all(|(i, (a, b))| a == b || in_record(i))
}

/// Whether the case's words store and it leaves a data doubleword
/// unrecorded. The console may change that doubleword, and only CellGov
/// would say it did not.
fn stores_unrecorded(case: &Case) -> bool {
    let stores = case_units(case).iter().any(|u| is_store(u));
    let recorded = recorded_data(case);
    stores
        && (0..DATA_BYTES)
            .step_by(8)
            .any(|off| !recorded.contains(&off))
}

/// Why the converter leaves the case out, or `Ok` when it converts it.
pub(super) fn skip_reason(
    case: &Case,
    start: &PpuStateSnapshot,
    runs: &[Run; 2],
) -> Result<(), Skip> {
    convertible(&case_units(case), case, start, runs).map(|_| ())
}

/// The register values a converted case ends with that no recorded slot
/// holds.
struct Ends {
    /// Each special-purpose register the words change, with its end value.
    sprs: Vec<(Spr, u64)>,
    vscr: u32,
}

/// The register values a converted case ends with, or why the case is
/// left out. `units` holds the [`case_units`] of the case.
fn convertible(
    units: &[String],
    case: &Case,
    start: &PpuStateSnapshot,
    runs: &[Run; 2],
) -> Result<Ends, Skip> {
    if units.is_empty() {
        return Err(Skip::OtherUnit);
    }
    representable(case, start, runs)
}

/// The register values a case ends with, or why a vector cannot
/// represent it, whatever units its words belong to.
fn representable(case: &Case, start: &PpuStateSnapshot, runs: &[Run; 2]) -> Result<Ends, Skip> {
    if has_flow(case) {
        return Err(Skip::Flow);
    }
    if recorded_data(case).iter().any(|&off| off + 8 > DATA_BYTES) {
        return Err(Skip::Memory);
    }
    if runs[0] != runs[1] {
        return Err(Skip::Varies);
    }
    if stores_unrecorded(case) {
        return Err(Skip::WritesUnrecorded);
    }
    let end = cellgov_end(case, start).ok_or(Skip::Refused)?;
    // A refusal only under other routine registers is a dependence on them.
    let moved = cellgov_end(case, &perturbed(start)).ok_or(Skip::ReadsRoutineRegister)?;
    if recorded(case, &end) != recorded(case, &moved) {
        return Err(Skip::ReadsRoutineRegister);
    }
    if !writes_only_recorded(case, start, &end) {
        return Err(Skip::WritesUnrecorded);
    }
    let vscr = vscr_end(case, start, &end, &runs[0])?;
    let sprs = spr_readbacks(case, start, &end.0, &runs[0]).ok_or(Skip::WritesUnrecorded)?;
    Ok(Ends { sprs, vscr })
}

pub(super) fn value<T>(value: T) -> ReferenceField<T> {
    ReferenceField::Value { value }
}

pub(super) fn unsupported<T>(reason: &str) -> ReferenceField<T> {
    ReferenceField::Unsupported {
        reason: reason.to_owned(),
    }
}

/// The vector's start: the state the case loads.
fn input_state(case: &Case, start: &PpuStateSnapshot) -> PpuReferenceInputState {
    let nonzero = |bank: &[u64]| {
        bank.iter()
            .enumerate()
            .filter(|(_, v)| **v != 0)
            .map(|(n, v)| (n as u8, *v))
            .collect()
    };
    PpuReferenceInputState {
        base: PpuReferenceStateBase::Zeroed,
        gpr: nonzero(&start.gpr),
        fpr: nonzero(&start.fpr),
        vr_hex: start
            .vr
            .iter()
            .enumerate()
            .filter(|(_, v)| **v != 0)
            .map(|(n, v)| (n as u8, format!("{v:032x}")))
            .collect(),
        pc: 0,
        cr: case.cr,
        lr: 0,
        ctr: 0,
        xer: case.xer,
        fpscr: Some(start.fpscr),
        vrsave: 0,
        vscr: Some(start.vscr),
        tb: 0,
        reservation: None,
    }
}

/// The runtime fields a console capture does not observe.
pub(super) fn unobserved_stop() -> PpuReferenceStop {
    const STOP: &str = "the console capture does not observe the runtime's stop attribution";
    PpuReferenceStop {
        reason: unsupported(STOP),
        fault: unsupported(STOP),
        pc: unsupported(STOP),
        lr: unsupported(STOP),
        syscall_lev: unsupported(STOP),
        faulting_ea: unsupported(STOP),
        fault_registers: unsupported(STOP),
        syscall_args: unsupported(STOP),
    }
}

/// The expected end of a case the console ran as `run`.
fn expected(
    case: &Case,
    start: &PpuStateSnapshot,
    run: &Run,
    ends: &Ends,
) -> PpuReferenceObservation {
    const RUNTIME: &str = "the console capture does not observe the runtime's effect pipeline";
    let words = case.words.len() as u64;
    let spr = |which: Spr| {
        ends.sprs
            .iter()
            .find_map(|&(s, v)| (s == which).then_some(v))
            .unwrap_or_else(|| which.of(start))
    };
    PpuReferenceObservation {
        state: PpuReferenceState {
            gpr: value(expected_gprs(case, start, run)),
            fpr: if floating(case) {
                value(expected_fprs(case, start, run))
            } else {
                unsupported("the fixed-point case records no floating-point register")
            },
            vr_hex: if vector_case(case) {
                value(expected_vrs(case, start, run))
            } else {
                unsupported(if floating(case) {
                    "the floating-point case records no vector register"
                } else {
                    "the fixed-point case records no vector register"
                })
            },
            pc: value(4 * words),
            cr: value(run.cr),
            lr: value(spr(Spr::Lr)),
            ctr: value(spr(Spr::Ctr)),
            xer: value(run.xer),
            fpscr: value(run.fpscr),
            vrsave: value(spr(Spr::Vrsave) as u32),
            vscr: value(ends.vscr),
            tb: ReferenceField::Undefined {
                reason: "the time base advances while the case runs".to_owned(),
            },
            reservation: value(None),
        },
        memory: value(expected_data(case, run)),
        stop: unobserved_stop(),
        retired: value(words),
        staged_effects: unsupported(RUNTIME),
        committed_effects: unsupported(RUNTIME),
        reservations: unsupported(RUNTIME),
        store_buffer: unsupported(RUNTIME),
        commit_error: unsupported(RUNTIME),
        fault_discarded: unsupported(RUNTIME),
    }
}

fn vector(
    probe: &str,
    source: &CaptureSource,
    case: &Case,
    start: &PpuStateSnapshot,
    run: &Run,
    ends: &Ends,
) -> PpuReferenceVector {
    PpuReferenceVector {
        name: format!("{probe}-{}", case.id),
        provenance: PpuReferenceProvenance::HardwareCapture {
            capture_id: format!("{probe}/{}", reference_profile()),
            device: source.device.clone(),
            environment: source.environment.clone(),
            source_sha256: source.frame_sha256.clone(),
        },
        words: case.words.clone(),
        initial_state: input_state(case, start),
        memory_base: MEMORY_BASE,
        initial_memory: data(case),
        expected: expected(case, start, run, ends),
    }
}

/// Every probe's cases, as candidate vectors per unit.
pub(super) fn convert(probes: &[String]) -> Conversion {
    convert_in(probes, Scope::All)
}

/// The candidates of each unit in `units`, equal to the ones [`convert`]
/// gives that unit. The conversion counts no skip.
///
/// A case gives a unit a candidate only when the unit is one of its
/// [`case_units`], so the function converts only those cases. It reads no
/// capture of a probe that has none of them.
pub(super) fn convert_units(probes: &[String], units: &[&str]) -> Conversion {
    convert_in(probes, Scope::Units(units))
}

/// How many cases each reason leaves out, equal to the count that
/// [`convert`] gives. The function builds no vector.
pub(super) fn skips(probes: &[String]) -> BTreeMap<Skip, usize> {
    convert_in(probes, Scope::Skips).skipped
}

/// What a conversion keeps.
#[derive(Clone, Copy)]
enum Scope<'a> {
    /// Every candidate and every skip.
    All,
    /// The candidates of these units, and no skip.
    Units(&'a [&'a str]),
    /// Every skip, and no candidate.
    Skips,
}

impl Scope<'_> {
    fn keeps(self, unit: &str) -> bool {
        match self {
            Self::All => true,
            Self::Units(units) => units.contains(&unit),
            Self::Skips => false,
        }
    }

    fn counts_skips(self) -> bool {
        !matches!(self, Self::Units(_))
    }

    /// Whether a case that covers `units` adds to the conversion.
    fn takes(self, units: &[String]) -> bool {
        self.counts_skips() || units.iter().any(|u| self.keeps(u))
    }
}

fn convert_in(probes: &[String], scope: Scope) -> Conversion {
    let mut out = Conversion::default();
    for probe in probes {
        convert_probe(probe, scope, &mut out);
    }
    out
}

fn convert_probe(probe: &str, scope: Scope, out: &mut Conversion) {
    let cases = table(probe);
    let units: Vec<Vec<String>> = cases.iter().map(case_units).collect();
    if !units.iter().any(|u| scope.takes(u)) {
        return;
    }
    let Some(console) = capture(probe, cases.len()) else {
        return;
    };
    let runs = match console {
        Capture::Done(runs) => runs,
        Capture::Ended { .. } => {
            ended_probe(probe, &cases, &units, scope, out);
            return;
        }
    };
    let source = capture_source(probe);
    for (index, ((case, units), runs)) in cases.iter().zip(&units).zip(&runs).enumerate() {
        if !scope.takes(units) {
            continue;
        }
        let start = case_start(case, index);
        let ends = match convertible(units, case, &start, runs) {
            Ok(ends) => ends,
            Err(skip) => {
                if scope.counts_skips() {
                    *out.skipped.entry(skip).or_default() += 1;
                }
                continue;
            }
        };
        let kept: Vec<&String> = units.iter().filter(|u| scope.keeps(u)).collect();
        let Some((last, rest)) = kept.split_last() else {
            continue;
        };
        let converted = vector(probe, &source, case, &start, &runs[0], &ends);
        for unit in rest {
            out.candidates
                .entry((*unit).clone())
                .or_default()
                .push(converted.clone());
        }
        out.candidates
            .entry((*last).clone())
            .or_default()
            .push(converted);
    }
}

/// The state case `index` starts from: the table's, with the FPSCR as the
/// probe routine's load leaves it and the VSCR a new thread starts with.
fn case_start(case: &Case, index: usize) -> PpuStateSnapshot {
    let mut s = case.initial(index, MEMORY_BASE);
    s.fpscr = loaded_fpscr(s.fpscr);
    s.vscr = ENTRY_VSCR;
    s
}

/// [PPC-Book1 p:87 s:4.2.2] FPSCR bit 1 is FEX, set when an exception bit
/// and its enable bit are both set; bit 2 is VX, the OR of the invalid
/// operation bits.
const FEX: u32 = 0x4000_0000;
const VX: u32 = 0x2000_0000;
/// [PPC-Book1 p:88 s:4.2.2] The invalid operation bits VXSNAN to VXVC,
/// VXSOFT and VXSQRT.
/// [PPC-Book1 p:89 s:4.2.2] VXCVI is the last invalid operation bit.
const VX_BITS: u32 = 0x01f8_0700;
/// [PPC-Book1 p:89 s:4.2.2] The enable bits VE, OE, UE, ZE and XE, in the
/// order of the exception bits VX, OX, UX, ZX and XX.
const ENABLES: [(u32, u32); 5] = [
    (VX, 0x80),
    (0x1000_0000, 0x40),
    (0x0800_0000, 0x20),
    (0x0400_0000, 0x10),
    (0x0200_0000, 0x08),
];
/// NI and bit 20, which no FPSCR write sets on the PPE: the
/// `ppu_fpscr_ni_write` capture shows each one clear after every write.
const UNSET_BITS: u32 = 0x0000_0804;

/// The FPSCR the probe routine's `mtfsf 0xFF` of `raw` leaves.
///
/// [PPC-Book1 p:121 s:4.6.8] `mtfsf` sets FEX and VX by the usual rule.
fn loaded_fpscr(raw: u32) -> u32 {
    let mut v = raw & !(FEX | VX | UNSET_BITS);
    if v & VX_BITS != 0 {
        v |= VX;
    }
    if ENABLES
        .iter()
        .any(|&(exception, enable)| v & exception != 0 && v & enable != 0)
    {
        v |= FEX;
    }
    v
}

/// Every case of a [`FACILITY_PROBES`] probe as a vector, in case order.
///
/// # Panics
///
/// Panics if:
///
/// - the console run ended;
/// - a vector cannot represent a case.
///
/// The list is empty when the probe has no capture under the reference
/// profile.
pub(super) fn facility_vectors(probe: &str) -> Vec<PpuReferenceVector> {
    let cases = table(probe);
    let Some(console) = capture(probe, cases.len()) else {
        return Vec::new();
    };
    let Capture::Done(runs) = console else {
        panic!("{probe}: the console run ended inside a case");
    };
    let source = capture_source(probe);
    cases
        .iter()
        .zip(&runs)
        .enumerate()
        .map(|(index, (case, runs))| {
            let start = case_start(case, index);
            let ends = representable(case, &start, runs)
                .unwrap_or_else(|skip| panic!("{probe} {}: {skip:?}", case.id));
            vector(probe, &source, case, &start, &runs[0], &ends)
        })
        .collect()
}

/// The cases of a probe whose console run ended the process.
///
/// A one-case probe of a floating-point load or store gives a vector that
/// expects a fault stop and nothing else: its misaligned access ends the
/// process. A scope that counts skips counts every other case as a skip.
fn ended_probe(
    probe: &str,
    cases: &[Case],
    units: &[Vec<String>],
    scope: Scope,
    out: &mut Conversion,
) {
    if let [unit] = &units.concat()[..] {
        if is_float_access(unit) {
            if scope.keeps(unit) {
                // The shared ended vector keeps only the case's GPR inputs.
                // The console also loaded the case's FPRs: the store's
                // source or the load's preset target. So take that bank
                // from the case's start.
                let mut v = ended_case_vector(probe);
                v.initial_state.fpr = input_state(&cases[0], &case_start(&cases[0], 0)).fpr;
                out.candidates.entry(unit.clone()).or_default().push(v);
            }
            return;
        }
    }
    if !scope.counts_skips() {
        return;
    }
    for case_units in units {
        let skip = if !case_units.is_empty() {
            Skip::Ended
        } else {
            Skip::OtherUnit
        };
        *out.skipped.entry(skip).or_default() += 1;
    }
}

/// Up to [`MAX_PPU_REFERENCE_VECTORS`] of `candidates`, chosen by the
/// floor features of `unit`.
fn select(unit: &str, candidates: &[PpuReferenceVector]) -> Vec<PpuReferenceVector> {
    let floor = floor(unit);
    let shown: Vec<BTreeSet<String>> = candidates
        .iter()
        .map(|v| features(&floor, unit, v))
        .collect();
    select_by(candidates, &shown)
}

/// Up to [`MAX_PPU_REFERENCE_VECTORS`] of `candidates`, in candidate order;
/// `shown[i]` is the features candidate `i` shows.
///
/// The selection takes two passes:
///
/// 1. The cover: each pick is the candidate that shows the most features
///    not yet shown, until no candidate adds one.
/// 2. The fill: `spread` order over the rest, up to the cap.
pub(super) fn select_by(
    candidates: &[PpuReferenceVector],
    shown: &[BTreeSet<String>],
) -> Vec<PpuReferenceVector> {
    let mut taken = vec![false; candidates.len()];
    let mut covered: BTreeSet<&String> = BTreeSet::new();
    let mut count = 0;
    while count < MAX_PPU_REFERENCE_VECTORS {
        let gain = |i: usize| shown[i].iter().filter(|f| !covered.contains(f)).count();
        let Some(best) = (0..candidates.len())
            .filter(|&i| !taken[i] && gain(i) > 0)
            .max_by_key(|&i| (gain(i), std::cmp::Reverse(i)))
        else {
            break;
        };
        taken[best] = true;
        covered.extend(&shown[best]);
        count += 1;
    }
    let rest: Vec<usize> = (0..candidates.len()).filter(|&i| !taken[i]).collect();
    let fill = MAX_PPU_REFERENCE_VECTORS - count;
    for i in spread(&rest.iter().collect::<Vec<_>>())
        .into_iter()
        .take(fill)
    {
        taken[*i] = true;
    }
    candidates
        .iter()
        .zip(&taken)
        .filter(|(_, t)| **t)
        .map(|(v, _)| v.clone())
        .collect()
}

/// `items` reordered so each prefix spreads across the whole: the first,
/// the last, then the midpoints of the gaps left, widest first.
fn spread<'a, T>(items: &[&'a T]) -> Vec<&'a T> {
    let n = items.len();
    if n <= 2 {
        return items.to_vec();
    }
    let mut taken = vec![false; n];
    let mut order = vec![0, n - 1];
    taken[0] = true;
    taken[n - 1] = true;
    let mut gaps = vec![(0, n - 1)];
    while !gaps.is_empty() {
        let mut next = Vec::new();
        for (lo, hi) in gaps {
            if hi - lo < 2 {
                continue;
            }
            let mid = lo + (hi - lo) / 2;
            if !taken[mid] {
                taken[mid] = true;
                order.push(mid);
            }
            next.push((lo, mid));
            next.push((mid, hi));
        }
        gaps = next;
    }
    order.into_iter().map(|i| items[i]).collect()
}

/// The set the converter writes for `unit`.
pub(super) fn unit_set(unit: &str, candidates: &[PpuReferenceVector]) -> PpuReferenceSet {
    PpuReferenceSet {
        schema_version: PPU_REFERENCE_SET_SCHEMA_VERSION,
        unit: PpuReferenceUnit::Instruction {
            mnemonic: unit.to_owned(),
        },
        vectors: select(unit, candidates),
    }
}

/// The text of a converted file: indented JSON in field order.
///
/// The text puts each of these on one line:
///
/// - an array of plain values;
/// - an object of at most two plain fields.
///
/// The text ends with a newline.
pub(super) fn render(set: &PpuReferenceSet) -> String {
    let pretty = serde_json::to_string_pretty(set).expect("a set serializes");
    let mut out: Vec<String> = Vec::new();
    let mut opens: Vec<usize> = Vec::new();
    for line in pretty.lines() {
        let body = line.trim_start();
        if !(body.starts_with(']') || body.starts_with('}')) {
            if body.ends_with('[') || body.ends_with('{') {
                opens.push(out.len());
            }
            out.push(line.to_owned());
            continue;
        }
        let open = opens.pop().expect("pretty JSON is balanced");
        let inner: Vec<&str> = out[open + 1..]
            .iter()
            .map(|l| l.trim().trim_end_matches(','))
            .collect();
        let plain = inner.iter().all(|l| !l.contains(['[', '{']));
        let array = out[open].ends_with('[');
        if !plain || (!array && inner.len() > 2) {
            out.push(line.to_owned());
            continue;
        }
        let joined = format!("{}{}{body}", out[open], inner.join(", "));
        out.truncate(open);
        out.push(joined);
    }
    out.join("\n") + "\n"
}

/// The file name a unit's set takes: the mnemonic, a record form's `.`
/// spelled `_dot`.
pub(super) fn file_name(unit: &str) -> String {
    format!("{}.json", unit.replace('.', "_dot"))
}
