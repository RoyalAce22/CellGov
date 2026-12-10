//! The case table: one row per case. The parser checks each row against
//! the registers and memory the probe routine leaves free for a case.

use std::path::PathBuf;

use cellgov_ppu::differential::PpuStateSnapshot;

/// The name of the reference console profile, which every capture here
/// is read from. The profiles file is read once per process.
///
/// # Panics
///
/// Panics if the tracked profiles file does not load.
pub fn reference_profile() -> String {
    static REFERENCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    REFERENCE
        .get_or_init(|| {
            cellgov_micro_suite::micro_suite!()
                .reference_profile()
                .unwrap_or_else(|e| panic!("{e}"))
        })
        .clone()
}

/// The GPRs a case may load or record; r0, r11 and r12 are the
/// routine's own, and r10 holds the memory buffer's address in a case
/// that has one.
const GPRS: std::ops::RangeInclusive<u8> = 3..=10;

/// The FPRs a case may load or record; f0 is the routine's own.
const FPRS: std::ops::RangeInclusive<u8> = 1..=13;

/// The VRs a case may load or record.
const VRS: std::ops::RangeInclusive<u8> = 1..=13;

/// The 8-byte record slots of one run.
pub(super) const SLOTS: usize = 4;

/// Bytes of the memory buffer a case may name: two reservation granules.
pub const MEM_BYTES: usize = 256;

/// The GPR that holds the memory buffer's address.
pub const MEM_BASE_GPR: u8 = 10;

/// A register or memory doubleword a case loads or records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reg {
    /// GPR `n`.
    Gpr(u8),
    /// FPR `n`.
    Fpr(u8),
    /// VR `n`; it takes two record slots.
    Vr(u8),
    /// The memory doubleword at this byte offset of the buffer.
    Mem(u16),
}

impl Reg {
    fn parse(text: &str) -> Result<Self, String> {
        let refuse = || format!("register {text:?} is not one a case may use");
        let (kind, n) = text.split_at_checked(1).ok_or_else(refuse)?;
        let n: u16 = n.parse().map_err(|_| refuse())?;
        let small = u8::try_from(n).ok();
        match (kind, small) {
            ("r", Some(n)) if GPRS.contains(&n) => Ok(Reg::Gpr(n)),
            ("f", Some(n)) if FPRS.contains(&n) => Ok(Reg::Fpr(n)),
            ("v", Some(n)) if VRS.contains(&n) => Ok(Reg::Vr(n)),
            ("m", _) if n.is_multiple_of(8) && usize::from(n) < MEM_BYTES => Ok(Reg::Mem(n)),
            _ => Err(refuse()),
        }
    }

    /// The record slots the register takes.
    pub fn width(self) -> usize {
        match self {
            Reg::Vr(_) => 2,
            _ => 1,
        }
    }

    /// Writes `v` into `s`; does nothing for a memory doubleword, which
    /// `s` does not hold.
    pub fn write(self, s: &mut PpuStateSnapshot, v: u128) {
        match self {
            Reg::Gpr(n) => s.gpr[usize::from(n)] = v as u64,
            Reg::Fpr(n) => s.fpr[usize::from(n)] = v as u64,
            Reg::Vr(n) => s.vr[usize::from(n)] = v,
            Reg::Mem(_) => {}
        }
    }

    /// The table's name for the register.
    pub fn name(self) -> String {
        match self {
            Reg::Gpr(n) => format!("r{n}"),
            Reg::Fpr(n) => format!("f{n}"),
            Reg::Vr(n) => format!("v{n}"),
            Reg::Mem(off) => format!("m{off}"),
        }
    }
}

/// One row of a case table.
#[derive(Debug, Clone)]
pub struct Case {
    /// Stable id.
    pub id: String,
    /// The words as assembly text, `;` between words.
    pub asm: String,
    /// The instruction words run in order.
    pub words: Vec<u32>,
    /// Registers loaded before the words, in table order.
    pub inputs: Vec<(Reg, u128)>,
    /// CR before the words.
    pub cr: u32,
    /// XER before the words.
    pub xer: u64,
    /// FPSCR before the words.
    pub fpscr: u32,
    /// The memory buffer before the words, zero-padded to
    /// [`MEM_BYTES`]; `None` when the case names no memory.
    pub mem: Option<Vec<u8>>,
    /// The registers recorded after the words, in table order.
    pub record: Vec<Reg>,
    /// Whether the case may end the process.
    pub may_end_process: bool,
}

impl Case {
    /// The value a recorded register holds before the words when no
    /// input names it: distinct per case and register, so an unchanged
    /// register shows.
    fn preset(&self, index: usize, reg: Reg) -> u128 {
        let tag = match reg {
            Reg::Gpr(n) => u64::from(n),
            Reg::Fpr(n) => 0x80 | u64::from(n),
            Reg::Vr(n) => 0x40 | u64::from(n),
            Reg::Mem(_) => unreachable!("memory takes its value from the case's buffer"),
        };
        let word = 0x5a5a_0000_0000_0000 | ((index as u64) << 8) | tag;
        match reg {
            Reg::Vr(_) => u128::from(word) << 64 | u128::from(!word),
            _ => u128::from(word),
        }
    }

    /// Every register loaded before the words: the inputs, then a preset
    /// for each recorded GPR, FPR or VR that no input names.
    pub fn loads(&self, index: usize) -> Vec<(Reg, u128)> {
        let mut out = self.inputs.clone();
        for &r in &self.record {
            if !matches!(r, Reg::Mem(_)) && !out.iter().any(|&(i, _)| i == r) {
                out.push((r, self.preset(index, r)));
            }
        }
        out
    }

    /// Each recorded register and its first record slot.
    ///
    /// A VR starts on an even slot, so `stvx` stores it 16-byte aligned.
    pub fn slots(&self) -> Vec<(Reg, usize)> {
        let mut next = 0;
        self.record
            .iter()
            .map(|&r| {
                if r.width() == 2 && next % 2 == 1 {
                    next += 1;
                }
                let at = next;
                next += r.width();
                (r, at)
            })
            .collect()
    }

    /// The state the words start from, with the memory buffer at
    /// `mem_base`.
    pub fn initial(&self, index: usize, mem_base: u64) -> PpuStateSnapshot {
        let mut s = PpuStateSnapshot::zero();
        for (r, v) in self.loads(index) {
            r.write(&mut s, v);
        }
        if self.mem.is_some() {
            s.gpr[usize::from(MEM_BASE_GPR)] = mem_base;
        }
        s.cr = self.cr;
        s.xer = self.xer;
        s.fpscr = self.fpscr;
        s
    }
}

fn hex(text: &str) -> Result<u128, String> {
    let digits = text
        .strip_prefix("0x")
        .ok_or_else(|| format!("{text:?} is not 0x-prefixed hex"))?;
    u128::from_str_radix(&digits.replace('_', ""), 16).map_err(|e| format!("{text:?}: {e}"))
}

fn hex_bytes(text: &str) -> Result<Vec<u8>, String> {
    let digits = text
        .strip_prefix("0x")
        .ok_or_else(|| format!("{text:?} is not 0x-prefixed hex"))?;
    if !digits.is_ascii() {
        return Err(format!("mem {text:?} is not hex"));
    }
    if digits.len() % 2 != 0 || digits.len() / 2 > MEM_BYTES {
        return Err(format!("mem holds {} hex digits", digits.len()));
    }
    (0..digits.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).map_err(|e| format!("mem: {e}")))
        .collect()
}

fn list(field: &str) -> impl Iterator<Item = &str> {
    field.split(',').filter(|s| !s.is_empty() && *s != "-")
}

/// A case table [`parse_table`] refuses: the reason, and the row at fault
/// when one row breaks a rule.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct CaseTableError(String);

/// Parses a case table.
///
/// # Errors
///
/// Returns [`CaseTableError`] when the header, a row, or the set of cases
/// breaks a rule of the table.
pub fn parse_table(text: &str) -> Result<Vec<Case>, CaseTableError> {
    parse_rows(text).map_err(CaseTableError)
}

fn parse_rows(text: &str) -> Result<Vec<Case>, String> {
    let mut lines = text.lines();
    let header = lines.next().ok_or("empty table")?;
    if header != "id\tasm\twords\tinputs\trecord\tmay_end_process" {
        return Err(format!("header {header:?}"));
    }
    let mut cases: Vec<Case> = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    for (n, line) in lines.enumerate() {
        let at = |e: String| format!("row {}: {e}", n + 1);
        let case = parse_row(line).map_err(at)?;
        if !ids.insert(case.id.clone()) {
            return Err(at(format!("duplicate id {:?}", case.id)));
        }
        cases.push(case);
    }
    if cases.iter().any(|c| c.may_end_process) && cases.len() != 1 {
        return Err("a case that may end the process must be its table's only case".into());
    }
    Ok(cases)
}

/// One row as a case, checked on its own.
fn parse_row(line: &str) -> Result<Case, String> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [id, asm, words, inputs, record, fatal] = fields[..] else {
        return Err(format!("{} fields", fields.len()));
    };
    let words = list(words)
        .map(|w| hex(w).and_then(|v| u32::try_from(v).map_err(|e| e.to_string())))
        .collect::<Result<Vec<u32>, String>>()?;
    if words.is_empty() {
        return Err("no words".into());
    }
    let mut case = Case {
        id: id.to_string(),
        asm: asm.to_string(),
        words,
        inputs: Vec::new(),
        cr: 0,
        xer: 0,
        fpscr: 0,
        mem: None,
        record: Vec::new(),
        may_end_process: match fatal {
            "0" => false,
            "1" => true,
            other => return Err(format!("may_end_process {other:?}")),
        },
    };
    for item in list(inputs) {
        load_input(&mut case, item)?;
    }
    for item in list(record) {
        let reg = Reg::parse(item)?;
        if case.record.contains(&reg) {
            return Err(format!("{reg:?} recorded twice"));
        }
        case.record.push(reg);
    }
    check_layout(&case)?;
    Ok(case)
}

/// Applies one `key=value` input to the case.
fn load_input(case: &mut Case, item: &str) -> Result<(), String> {
    let (key, value) = item
        .split_once('=')
        .ok_or_else(|| format!("input {item:?}"))?;
    if key == "mem" {
        if case.mem.is_some() {
            return Err("mem loaded twice".into());
        }
        let mut bytes = hex_bytes(value)?;
        bytes.resize(MEM_BYTES, 0);
        case.mem = Some(bytes);
        return Ok(());
    }
    let value = hex(value)?;
    match key {
        "cr" => case.cr = narrow(key, value)?,
        "xer" => case.xer = narrow(key, value)?,
        "fpscr" => case.fpscr = narrow(key, value)?,
        reg => load_reg(case, reg, value)?,
    }
    Ok(())
}

/// Applies one register input to the case.
fn load_reg(case: &mut Case, key: &str, value: u128) -> Result<(), String> {
    let reg = Reg::parse(key)?;
    if matches!(reg, Reg::Mem(_)) {
        return Err(format!("{key}: memory is loaded with mem="));
    }
    if !matches!(reg, Reg::Vr(_)) {
        narrow::<u64>(key, value)?;
    }
    if case.inputs.iter().any(|&(r, _)| r == reg) {
        return Err(format!("{reg:?} loaded twice"));
    }
    case.inputs.push((reg, value));
    Ok(())
}

/// `value` as the input `key`'s width, or the refusal naming both.
fn narrow<T: TryFrom<u128>>(key: &str, value: u128) -> Result<T, String> {
    T::try_from(value).map_err(|_| format!("{key} {value:#x}"))
}

/// Refuses a case whose memory or records the probe routine cannot place.
fn check_layout(case: &Case) -> Result<(), String> {
    if case.mem.is_none() && case.record.iter().any(|r| matches!(r, Reg::Mem(_))) {
        return Err("a memory record needs mem=".into());
    }
    let base = Reg::Gpr(MEM_BASE_GPR);
    if case.mem.is_some()
        && (case.record.contains(&base) || case.inputs.iter().any(|&(r, _)| r == base))
    {
        return Err(format!("r{MEM_BASE_GPR} holds the memory buffer's address"));
    }
    let used = case.slots().last().map_or(0, |&(r, at)| at + r.width());
    if used > SLOTS {
        return Err(format!("the records take {used} slots"));
    }
    Ok(())
}

/// The directory of the microtest `probe`.
///
/// # Panics
///
/// Panics if the suite holds no such microtest.
pub fn probe_dir(probe: &str) -> PathBuf {
    cellgov_micro_suite::microtest_dir!(probe)
}

/// The probe's parsed case table. A family case's table is its one row,
/// so the case is case 0, as in the ELF that its build gives it.
///
/// # Panics
///
/// Panics if the probe's case table cannot be read or does not parse.
pub fn table(probe: &str) -> Vec<Case> {
    let text = cellgov_micro_suite::micro_suite!()
        .case_table(probe)
        .unwrap_or_else(|e| panic!("{probe}: {e}"));
    parse_table(&text).unwrap_or_else(|e| panic!("{probe}: case table: {e}"))
}

#[cfg(test)]
#[path = "tests/table_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/reference_profile_tests.rs"]
mod reference_profile_tests;
