//! Resolves the number of each LV1 hypercall site over the control-flow
//! graph of all the executable segments of one ELF.
//!
//! The walk goes backward from `sc` along every path that can reach it.
//! A path steps back over a fall-through or over a direct branch, and a
//! direct branch may come from another segment. An absolute branch that
//! may run in real mode also reaches the word at the real address of its
//! target. A `bcctr` or `bclr` that may run in 32-bit mode also reaches
//! the word at the low-order 32 bits of its target. Each path must end at
//! an `li r11` that loads the same constant. Some paths end where the
//! walk cannot see r11:
//! - a word that may write r11;
//! - a call, which may change r11 before it returns;
//! - a word that control can enter in another way, which
//!   [`crate::indirect_entry`] bounds.
//!
//! Each of these leaves the site unresolved. A `bcctr`, `bclr` or `rfid`
//! whose target the bound lost leaves every site unresolved. A path also
//! ends at a word that nothing enters, such as a `nop` after `blr`. That
//! path loads no constant.

use std::collections::{BTreeMap, BTreeSet};

use cellgov_ps3_abi::hw::ppc_isa::PPC_SC_1;
use cellgov_ps3_abi::hw::ppu_mmu::REAL_MODE_IGNORED_EA;

use crate::caller_census::{maybe_clobbers_r11, CallerSite};
use crate::indirect_entry::IndirectBound;
use crate::instruction::PpuInstruction;
use crate::local_cfg::is_unconditional;

/// Most words the walk of one site visits before it leaves the site
/// unresolved.
const HYPERCALL_WALK_LIMIT: usize = 1024;

/// The words of one executable segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CodeSegment {
    /// The address of the first word.
    pub(crate) vaddr: u64,
    /// The big-endian words of the segment's file bytes.
    pub(crate) words: Vec<u32>,
}

impl CodeSegment {
    /// Each word, with its address.
    pub(crate) fn addressed(&self) -> impl Iterator<Item = (u64, u32)> + '_ {
        self.words
            .iter()
            .enumerate()
            .map(|(index, &raw)| (self.vaddr + (index as u64) * 4, raw))
    }

    fn word_at(&self, address: u64) -> Option<u32> {
        let offset = address.checked_sub(self.vaddr)?;
        if offset % 4 != 0 {
            return None;
        }
        self.words.get(usize::try_from(offset / 4).ok()?).copied()
    }
}

/// The executable segments of one ELF, in program-header order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Code {
    segments: Vec<CodeSegment>,
}

impl Code {
    pub(crate) fn new(segments: Vec<CodeSegment>) -> Self {
        Self { segments }
    }

    pub(crate) fn segments(&self) -> &[CodeSegment] {
        &self.segments
    }

    /// The word at `address` in each segment that holds one there.
    pub(crate) fn words_at(&self, address: u64) -> impl Iterator<Item = u32> + '_ {
        self.segments
            .iter()
            .filter_map(move |segment| segment.word_at(address))
    }

    /// Whether a segment holds a word at `address`.
    pub(crate) fn holds(&self, address: u64) -> bool {
        self.words_at(address).next().is_some()
    }

    /// The address of each word that a segment holds at the real address
    /// of `address`.
    ///
    /// The real address of a word is its address without EA bits 0 and 1.
    /// The kernel run loads each kernel segment at that real address.
    ///
    /// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
    /// [PPC-Book3 p:30 s:4.2.6.2] The offset real mode mechanism compares EA bits 2:63 with the RMLR limit and ORs them with the RMOR offset.
    pub(crate) fn real_aliases(&self, address: u64) -> impl Iterator<Item = u64> + '_ {
        real_forms(address).filter(|&alias| self.holds(alias))
    }

    /// The address of each word that a `bcctr` or `bclr` in real mode can
    /// enter with `target` in CTR or LR.
    ///
    /// With MSR\[SF\] and MSR bit 1 at 0, the branch takes only the
    /// low-order 32 bits of the target. So the words are these:
    /// - each word at the real address of the target word;
    /// - each word at the real address of its low word.
    ///
    /// The list can hold a word more than once.
    ///
    /// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
    /// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
    pub(crate) fn real_branch_aliases(&self, target: u64) -> impl Iterator<Item = u64> + '_ {
        self.real_aliases(target & !0b11)
            .chain(self.real_aliases(low_word(target)))
    }
}

/// The four addresses that have the real address of `address`: `address`
/// with each value of EA bits 0 and 1.
///
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
/// [PPC-Book3 p:30 s:4.2.6.2] The offset real mode mechanism compares EA bits 2:63 with the RMLR limit and ORs them with the RMOR offset.
pub(crate) fn real_forms(address: u64) -> impl Iterator<Item = u64> {
    let real = address & !REAL_MODE_IGNORED_EA;
    (0..4u64).map(move |bits| real | (bits << REAL_MODE_IGNORED_EA.trailing_zeros()))
}

/// What one word does to r11 on the path that falls through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    /// No path falls through the word.
    Stops,
    /// The word leaves r11 as it was.
    Keeps,
    /// The word loads this constant into r11.
    Loads(u16),
    /// The word may change r11 in a way the walk cannot follow.
    Unknown,
}

/// The sites in `code`: each word that is exactly `sc 1`, with the
/// number every path to it loads into r11.
///
/// `bound` holds the words that control may enter other than by a
/// direct branch or a fall-through. `real_mode_starts` holds the words
/// where control enters in real mode at the ELF entry or at an
/// interrupt. The scan adds the words that the real-mode switches of
/// `bound` enter.
///
/// An unbounded switch of `bound` can put control into real mode at any
/// word, so then every word may run in real mode. A `bcctr` or `bclr`
/// that may run in real mode can reach each word that
/// [`real_indirect_words`] gives. A `bcctr` or `bclr` that may run in
/// 32-bit mode, and an unbounded 32-bit switch of `bound`, can reach each
/// word that [`low_indirect_words`] gives. A `bcctr`, `bclr` or `rfid`
/// whose target `bound` lost can enter any word in either mode, so it
/// leaves every site unresolved.
pub(crate) fn scan(
    code: &Code,
    bound: &IndirectBound,
    real_mode_starts: &BTreeSet<u64>,
) -> Vec<CallerSite> {
    let real_mode = if bound.unbounded_switches.is_empty() {
        let mut starts = real_mode_starts.clone();
        starts.extend(switched_words(code, bound));
        real_mode_words(code, &starts, bound)
    } else {
        RealMode::Every
    };
    let lost = !bound.lost_targets.is_empty();
    let branches = branch_sources(code, &real_mode);
    let falls = real_fall_sources(code, &real_mode, bound);
    let mut entries = entered(code, bound, &real_mode);
    // [PPC-Book3 p:13 s:2.3] `rfid` fetches from 32 zeros || SRR0 32:61 || 0b00 when SF = 0 in the new MSR.
    // An unbounded 32-bit switch itself enters the low word of an SRR0
    // that the image names, also when the code has no `bcctr` or `bclr`.
    if !bound.unbounded_mode32_switches.is_empty() || branches_in_mode32(code, bound) {
        entries.extend(low_indirect_words(code, bound));
    }
    code.segments
        .iter()
        .flat_map(CodeSegment::addressed)
        .filter(|&(_, raw)| raw == PPC_SC_1)
        .map(|(address, _)| CallerSite {
            address,
            ordinal: if lost {
                None
            } else {
                resolve(code, &branches, &falls, &entries, address)
            },
        })
        .collect()
}

/// The words that control may enter other than by a direct branch or a
/// fall-through:
/// - the entries of `bound`;
/// - each target of `bound` that a segment holds;
/// - each word that [`Code::real_branch_aliases`] gives for a target of
///   `bound` whose writer is in `real_mode`;
/// - each word at the real address of a real-mode switch of `bound`;
/// - each word of [`IndirectBound::mode32_switches`], such as the word
///   at the low-order 32 bits of CIA + 4 after an `mtmsrd` above 4 GiB
///   that clears MSR\[SF\] and keeps translation on;
/// - when a `bcctr` or `bclr` may run in real mode, each word that
///   [`real_indirect_words`] gives;
/// - each word that [`return_aliases`] gives for a branch in
///   `real_mode`, where a `bclr` in real mode returns from that call.
///
/// A real-mode switch reaches the word at the real address of its
/// target, and an indirect branch in real mode reaches the words that
/// [`Code::real_branch_aliases`] gives. The entries of `bound` miss those
/// words when no segment holds the target address itself. They also miss
/// some targets, such as the word after a call, where a `bclr` returns.
///
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00, and `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
/// [PPC-Book1 p:15 s:1.12] A change from 64-bit mode to 32-bit mode sets the high-order 32 bits of the next instruction address to 0.
fn entered(code: &Code, bound: &IndirectBound, real_mode: &RealMode) -> BTreeSet<u64> {
    let mut entries = bound.entries.clone();
    entries.extend(switched_words(code, bound));
    entries.extend(bound.mode32_switches.iter().copied());
    entries.extend(return_aliases(code, |call| real_mode.contains(call)));
    if real_mode.branches_indirectly() {
        entries.extend(real_indirect_words(code, bound));
    }
    for (by, targets) in &bound.targets {
        let real = real_mode.contains(*by);
        for &target in targets {
            if code.holds(target) {
                entries.insert(target);
            }
            if real {
                entries.extend(code.real_branch_aliases(target));
            }
        }
    }
    entries
}

/// Whether a `bcctr` or a `bclr` of `code` may run in real mode with a
/// target that `bound` does not hold, as [`scan`] finds it with the same
/// `bound` and `real_mode_starts`.
///
/// An unbounded switch of `bound` can put control into real mode at any
/// word, so then the result is true.
pub(crate) fn branches_in_real_mode(
    code: &Code,
    bound: &IndirectBound,
    real_mode_starts: &BTreeSet<u64>,
) -> bool {
    if !bound.unbounded_switches.is_empty() {
        return true;
    }
    let mut starts = real_mode_starts.clone();
    starts.extend(switched_words(code, bound));
    real_mode_words(code, &starts, bound).branches_indirectly()
}

/// The words of the code that may run in real mode.
#[derive(Debug)]
enum RealMode {
    Every,
    /// The words that [`real_mode_words`] gives.
    Words {
        words: BTreeSet<u64>,
        /// Whether one of `words` is a `bcctr` or a `bclr`.
        indirect: bool,
    },
}

impl RealMode {
    /// Whether the word at `address` may run in real mode.
    fn contains(&self, address: u64) -> bool {
        match self {
            Self::Every => true,
            Self::Words { words, .. } => words.contains(&address),
        }
    }

    /// Whether a `bcctr` or a `bclr` may run in real mode.
    ///
    /// Under [`Self::Every`], an unbounded switch can also reach each
    /// address that the bound holds.
    fn branches_indirectly(&self) -> bool {
        match self {
            Self::Every => true,
            Self::Words { indirect, .. } => *indirect,
        }
    }
}

/// The words that a `bcctr` or `bclr` may reach in real mode.
///
/// The set holds each word that [`Code::real_branch_aliases`] gives for
/// each of these:
/// - an entry of `bound` or a word of [`IndirectBound::real_named`], for
///   a branch that no CTR or LR write of `bound` reaches;
/// - a target of `bound`, also one whose writer did not run in real
///   mode;
/// - the word after a branch that links, with the LR that the branch
///   wrote.
///
/// `bound` keys each target by the word that wrote CTR or LR. The scan
/// cannot tell which branch reaches a target, so it keeps every target.
pub(crate) fn real_indirect_words<'a>(
    code: &'a Code,
    bound: &'a IndirectBound,
) -> impl Iterator<Item = u64> + 'a {
    bound
        .entries
        .iter()
        .chain(&bound.real_named)
        .chain(bound.targets.values().flatten())
        .copied()
        .chain(return_points(code))
        .flat_map(|address| code.real_branch_aliases(address))
}

/// The words that a `bcctr` or `bclr` may reach in 32-bit mode with
/// MSR\[IR\] at 1.
///
/// The set holds the word at the low-order 32 bits of each of these:
/// - an entry of `bound` or a word of [`IndirectBound::low_named`], for
///   a branch that no CTR or LR write of `bound` reaches;
/// - a target of `bound`;
/// - the word after a branch that links, with the LR that the branch
///   wrote.
///
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
pub(crate) fn low_indirect_words<'a>(
    code: &'a Code,
    bound: &'a IndirectBound,
) -> impl Iterator<Item = u64> + 'a {
    bound
        .entries
        .iter()
        .chain(bound.targets.values().flatten())
        .copied()
        .chain(return_points(code))
        .map(low_word)
        .filter(|&word| code.holds(word))
        .chain(bound.low_named.iter().copied())
}

/// The word at the low-order 32 bits of `address`, with bits 62 and 63
/// at 0: the word that a `bcctr` or `bclr` to `address` reaches in
/// 32-bit mode.
///
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00, and `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
pub(crate) fn low_word(address: u64) -> u64 {
    address & u64::from(u32::MAX) & !0b11
}

/// The address of the last word below 4 GiB.
///
/// In 32-bit mode the effective address is the low-order 32 bits of the
/// 64-bit result. So a word that runs in 32-bit mode has a fetch address
/// at or below this address, and the word after it is the word at 0.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, the low-order 32 bits of the 64-bit result comprise the effective address, and the effective address arithmetic wraps from 2^32 - 1 to 0.
pub(crate) const LAST_LOW_WORD: u64 = 0xFFFF_FFFC;

/// Whether the word at `address` lies above 4 GiB and has a real address
/// at or below [`LAST_LOW_WORD`].
///
/// With MSR\[IR\] at 0 such a word runs at its real address. So it can
/// run in 32-bit mode, but only in real mode.
///
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
fn high_with_low_real(address: u64) -> bool {
    address > LAST_LOW_WORD && address & !REAL_MODE_IGNORED_EA <= LAST_LOW_WORD
}

/// The addresses that the direct branch at `address` with the 64-bit
/// target `target` can reach.
///
/// The census does not record which words run in 32-bit mode. So the
/// branch reaches these addresses:
/// - `target`;
/// - for a word at or below [`LAST_LOW_WORD`], the low-order 32 bits of
///   `target`;
/// - for a word that [`high_with_low_real`] holds, each address that
///   [`real_forms`] gives for the low-order 32 bits of `target`, when
///   their real address is not the real address of `target`.
///
/// Another word above 4 GiB runs only in 64-bit mode, so its branch
/// reaches only `target`.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, the low-order 32 bits of the 64-bit result comprise the effective address, and the effective address arithmetic wraps from 2^32 - 1 to 0.
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
pub(crate) fn direct_reach(address: u64, target: u64) -> impl Iterator<Item = u64> {
    let low = low_word(target);
    let real = high_with_low_real(address) && low != target & !REAL_MODE_IGNORED_EA;
    std::iter::once(target)
        .chain((address <= LAST_LOW_WORD && low != target).then_some(low))
        .chain(real.then(|| real_forms(low)).into_iter().flatten())
}

/// The addresses of the word after the word at `address`, on its
/// fall-through or as the return point of a branch that links:
/// - CIA + 4;
/// - in 32-bit mode, the word at 0 after the word at [`LAST_LOW_WORD`];
/// - in 32-bit real mode, each address that [`real_forms`] gives for 0
///   after a word that [`high_with_low_real`] holds at the real address
///   [`LAST_LOW_WORD`].
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, the low-order 32 bits of the 64-bit result comprise the effective address, and the effective address arithmetic wraps from 2^32 - 1 to 0.
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, a branch with LK = 1 places its effective address into LR with the high-order 32 bits at 0.
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
pub(crate) fn next_words(address: u64) -> impl Iterator<Item = u64> {
    let wraps_real =
        high_with_low_real(address) && address & !REAL_MODE_IGNORED_EA == LAST_LOW_WORD;
    address
        .checked_add(4)
        .into_iter()
        .chain((address == LAST_LOW_WORD).then_some(0))
        .chain(wraps_real.then(|| real_forms(0)).into_iter().flatten())
}

/// The address of each word whose [`next_words`] holds `address`.
fn previous_words(address: u64) -> impl Iterator<Item = u64> {
    let high_last = real_forms(LAST_LOW_WORD).filter(|&form| form > LAST_LOW_WORD);
    address
        .checked_sub(4)
        .into_iter()
        .chain((address == 0).then_some(LAST_LOW_WORD))
        .chain(
            (address & !REAL_MODE_IGNORED_EA == 0)
                .then_some(high_last)
                .into_iter()
                .flatten(),
        )
}

/// Whether the step from the word at `address` to `to` runs only in
/// 32-bit real mode, where `step` is its step in 64-bit mode.
///
/// A word above 4 GiB runs in 32-bit mode only in real mode. So each of
/// its steps that [`direct_reach`] or [`next_words`] gives, other than
/// `step`, goes to a real address. When no segment holds that address,
/// control leaves the held code only if the word can run in 32-bit mode,
/// as [`leaves_in_real_mode32`] finds it.
pub(crate) fn real_mode32_step(address: u64, step: u64, to: u64) -> bool {
    address > LAST_LOW_WORD && to != step
}

/// Whether a word above 4 GiB that can run in 32-bit real mode has a step
/// in that mode to a real address that no segment holds.
///
/// A word can run in 32-bit mode if control can reach it from a word of
/// `mode32` by fall-throughs and direct branches, as
/// [`branches_in_mode32`] walks them. When `unbounded` is set, or the
/// walk reaches a `bcctr` or `bclr`, control can run any word in 32-bit
/// mode.
///
/// The walk also goes to each word at the real address of each step. An
/// `mtmsr` can clear MSR\[IR\] and keep 32-bit mode. In real mode a step
/// goes to its real address, also when no segment holds the step address
/// itself.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, the low-order 32 bits of the 64-bit result comprise the effective address, and the effective address arithmetic wraps from 2^32 - 1 to 0.
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
/// [PPC-Book3 p:91 s:8.3] `mtmsr` with L = 0 sets MSR\[IR\] from RS and does not alter the high-order 32 bits of the MSR.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
pub(crate) fn leaves_in_real_mode32(code: &Code, mode32: &BTreeSet<u64>, unbounded: bool) -> bool {
    let any_word = || {
        code.segments
            .iter()
            .flat_map(CodeSegment::addressed)
            .any(|(address, raw)| leaves_in_real_mode32_at(code, address, raw))
    };
    if unbounded {
        return any_word();
    }
    let mut reached = BTreeSet::new();
    let mut pending: Vec<u64> = mode32.iter().copied().collect();
    while let Some(at) = pending.pop() {
        if !reached.insert(at) {
            continue;
        }
        for raw in code.words_at(at) {
            if is_indirect_branch(raw) {
                return any_word();
            }
            if leaves_in_real_mode32_at(code, at, raw) {
                return true;
            }
            if flow(raw) != Flow::Stops {
                pending.extend(next_words(at).flat_map(real_forms));
            }
            let taken = direct_target(at, raw)
                .into_iter()
                .flat_map(|target| direct_reach(at, target));
            pending.extend(taken.flat_map(real_forms));
        }
    }
    false
}

/// Whether the word `raw` at `address` has a step that runs only in 32-bit
/// real mode, as [`real_mode32_step`] states, to a real address that no
/// segment holds.
fn leaves_in_real_mode32_at(code: &Code, address: u64, raw: u32) -> bool {
    let unheld = |forms: Vec<u64>| !forms.is_empty() && !forms.iter().any(|&to| code.holds(to));
    let after = address.wrapping_add(4);
    let falls: Vec<u64> = next_words(address)
        .filter(|&next| flow(raw) != Flow::Stops && real_mode32_step(address, after, next))
        .collect();
    let taken: Vec<u64> = direct_target(address, raw)
        .into_iter()
        .flat_map(|target| {
            direct_reach(address, target).filter(move |&to| real_mode32_step(address, target, to))
        })
        .collect();
    unheld(falls) || unheld(taken)
}

/// Whether a `bcctr` or `bclr` of `code` may run in 32-bit mode, with
/// MSR\[SF\] and MSR bit 1 at 0.
///
/// Only an `rfid`, an `hrfid` or an `mtmsrd` can clear the two bits. The
/// scan does not follow HSRR0 and HSRR1, so it takes each `hrfid` as an
/// unbounded 32-bit switch. A branch, an `mtmsr`
/// and the return of an `sc` keep the bits. An interrupt sets MSR\[SF\]
/// to 1. The kernel run starts thread 0 with MSR\[SF\] at 1. So a branch
/// may run in 32-bit mode in one of these cases:
/// - control can reach it from a word of
///   [`IndirectBound::mode32_switches`] by fall-throughs and direct
///   branches;
/// - an unbounded 32-bit switch of `bound` can put control at any word.
///
/// A path from a switch word leaves the fall-throughs and direct
/// branches only at a `bcctr` or `bclr`, so the walk stops at the first
/// one.
///
/// The walk also goes to each word at the real address of each step. An
/// `mtmsr` can clear MSR\[IR\] and keep 32-bit mode. In real mode a step
/// goes to its real address, which a segment can hold at another form.
///
/// [PPC-Book3 p:91 s:8.3] `mtmsr` with L = 0 sets MSR\[IR\] from RS and does not alter the high-order 32 bits of the MSR.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
/// [PPC-Book3 p:13 s:2.3] `hrfid` places the OR of HSRR1 bits 0 and 1 into MSR\[SF\].
/// [PPC-Book3 p:62 s:5.4] An interrupt sets MSR bits IR and DR to 0 and MSR bit SF to 1.
/// [PPC-Book1 p:25 s:2.4] The registers that `bclr` and `bcctr` alter are CTR and LR, so the MSR at the target is the MSR at the branch.
pub(crate) fn branches_in_mode32(code: &Code, bound: &IndirectBound) -> bool {
    if !bound.unbounded_mode32_switches.is_empty() {
        return code
            .segments
            .iter()
            .flat_map(CodeSegment::addressed)
            .any(|(_, raw)| is_indirect_branch(raw));
    }
    let mut reached = BTreeSet::new();
    let mut pending: Vec<u64> = bound.mode32_switches.iter().copied().collect();
    while let Some(at) = pending.pop() {
        if !reached.insert(at) {
            continue;
        }
        for raw in code.words_at(at) {
            if is_indirect_branch(raw) {
                return true;
            }
            if flow(raw) != Flow::Stops {
                pending.extend(next_words(at).flat_map(real_forms));
            }
            let taken = direct_target(at, raw)
                .into_iter()
                .flat_map(|target| direct_reach(at, target));
            pending.extend(taken.flat_map(real_forms));
        }
    }
    false
}

/// The address of the word after each branch of `code` that links.
///
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
/// [PPC-Book1 p:25 s:2.4] `bclr` and `bcctr` with LK = 1 also set LR to CIA + 4.
fn return_points(code: &Code) -> impl Iterator<Item = u64> + '_ {
    code.segments
        .iter()
        .flat_map(CodeSegment::addressed)
        .filter(|&(_, raw)| links(raw))
        .flat_map(|(address, _)| next_words(address))
}

/// Each word at a real address of a return point of `code`, other than
/// the return point itself, for each branch that links and whose address
/// `calls` takes.
///
/// A `bclr` in real mode that returns from such a call enters these
/// words. The return point is the word after the branch.
///
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
pub(crate) fn return_aliases<'a>(
    code: &'a Code,
    calls: impl Fn(u64) -> bool + 'a,
) -> impl Iterator<Item = u64> + 'a {
    code.segments
        .iter()
        .flat_map(CodeSegment::addressed)
        .filter(move |&(address, raw)| links(raw) && calls(address))
        .flat_map(|(address, _)| next_words(address))
        .flat_map(|next| code.real_aliases(next).filter(move |&alias| alias != next))
}

/// Whether the word `raw` is a branch that writes LR.
fn links(raw: u32) -> bool {
    matches!(
        crate::decode::decode(raw),
        Ok(PpuInstruction::B { link: true, .. }
            | PpuInstruction::Bc { link: true, .. }
            | PpuInstruction::Bclr { link: true, .. }
            | PpuInstruction::Bcctr { link: true, .. })
    )
}

/// Whether the word `raw` is a `bcctr` or a `bclr`.
fn is_indirect_branch(raw: u32) -> bool {
    matches!(
        crate::decode::decode(raw),
        Ok(PpuInstruction::Bcctr { .. } | PpuInstruction::Bclr { .. })
    )
}

/// Each word of `code` at the real address of a real-mode switch of
/// `bound`, where control runs in real mode.
fn switched_words<'a>(code: &'a Code, bound: &'a IndirectBound) -> impl Iterator<Item = u64> + 'a {
    bound
        .real_mode_switches
        .iter()
        .flat_map(|&address| code.real_aliases(address))
}

/// Each address that a direct branch of `code` reaches, with the
/// addresses of the branches that reach it. The map omits a target that
/// no segment holds.
///
/// `real_mode` holds the words that may run in real mode.
fn branch_sources(code: &Code, real_mode: &RealMode) -> BTreeMap<u64, Vec<u64>> {
    let mut sources: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for (address, raw) in code.segments.iter().flat_map(CodeSegment::addressed) {
        for target in direct_targets(code, address, raw, real_mode.contains(address)) {
            sources.entry(target).or_default().push(address);
        }
    }
    sources
}

/// The words of `code` that the direct branch `raw` at `address` can
/// reach, or no words when `raw` is not a direct branch.
///
/// The branch reaches each address that [`direct_reach`] gives. When
/// `real_mode` is set, the branch may run in real mode. The branch there
/// also reaches each word whose real address is the real address of one
/// of those addresses. A relative target has the same real address at
/// each form of the branch word.
///
/// [PPC-Book1 p:24 s:2.4] `b` and `bc` reach CIA + EXTS(displacement), or EXTS(displacement) when AA = 1.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
fn direct_targets(code: &Code, address: u64, raw: u32, real_mode: bool) -> BTreeSet<u64> {
    let mut targets = BTreeSet::new();
    let reached = direct_target(address, raw)
        .into_iter()
        .flat_map(|target| direct_reach(address, target));
    for target in reached {
        if code.holds(target) {
            targets.insert(target);
        }
        if real_mode {
            targets.extend(code.real_aliases(target));
        }
    }
    targets
}

/// Each word of `code` that a real-mode fall-through enters at another
/// form of its address, with the words that fall through into it.
///
/// A word in `real_mode` falls through to the real address of each of
/// its [`next_words`]. A segment can hold that real address at another
/// form, which [`previous_words`] does not give. A word that ends real
/// mode, as [`real_mode_words`] finds it, falls through in another mode.
///
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
fn real_fall_sources(
    code: &Code,
    real_mode: &RealMode,
    bound: &IndirectBound,
) -> BTreeMap<u64, BTreeSet<u64>> {
    let mut sources: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    let words = code.segments.iter().flat_map(CodeSegment::addressed);
    for (address, raw) in words.filter(|&(address, _)| real_mode.contains(address)) {
        let ends_real_mode = returns_from_interrupt(raw) || bound.translation_on.contains(&address);
        if flow(raw) == Flow::Stops || ends_real_mode {
            continue;
        }
        for next in next_words(address) {
            for alias in code.real_aliases(next).filter(|&alias| alias != next) {
                sources.entry(alias).or_default().insert(address);
            }
        }
    }
    sources
}

/// The words of `code` that may run in real mode: each word that control
/// can reach from a word of `starts` with these steps:
/// - a fall-through;
/// - a direct branch;
/// - from a word that writes CTR or LR, an indirect branch to each
///   address that `bound` gives the word as a target;
/// - from a `bcctr` or a `bclr` that is not one of the
///   [`IndirectBound::closed_branches`], an indirect branch to each word
///   that [`real_indirect_words`] gives.
///
/// A closed branch reaches only the targets of the words that wrote its
/// CTR or LR constants, and the walk takes those from the writers.
///
/// An indirect branch reaches each word that [`Code::real_branch_aliases`]
/// gives for its target. The set does not hold a word
/// that runs in real mode only after an unbounded switch, which [`scan`]
/// handles. The scan does not follow HSRR0 and HSRR1, so each `hrfid` is
/// such a switch.
///
/// An `rfid` or an `hrfid` does not fall through. Its next word runs in
/// real mode only as the target of a real-mode switch, which `starts`
/// holds. The walk does not fall through a word of
/// [`IndirectBound::translation_on`] either, because the next word runs
/// with MSR\[IR\] at 1.
///
/// The walk also follows LR. After a real-mode branch that links, LR
/// holds a return point: the word after a branch that links. The walk
/// closes a `bclr` that each real-mode path reaches with a return point
/// in LR. Such a `bclr` reaches only the words at the real address of a
/// return point, and the walk reaches those words from the call. LR can
/// hold any other value in these cases:
/// - at a word of `starts`, which an interrupt or a switch enters;
/// - after an `mtlr`, an `sc`, a word that does not decode or a word
///   that the PPE does not implement;
/// - at a word that [`Code::real_branch_aliases`] gives for a target of
///   `bound`, also when the walk does not reach the CTR or LR writer of
///   that target;
/// - at a word that an open `bcctr` or `bclr` can reach.
///
/// A routine that a real-mode call enters returns to the word after
/// the call with that return point in LR, as the bound takes a call to
/// return.
///
/// [PPC-Book1 p:25 s:2.4] The registers that `bclr` and `bcctr` alter are CTR and LR, so the MSR at the target is the MSR at the branch.
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
/// [PPC-Book1 p:81 s:3.3.13] `mtlr` copies RS into LR.
/// [PPC-Book3 p:4 s:1.6.1] `mtmsr` and `mtmsrd` with L = 0 are context synchronizing, so the words that follow them are fetched and run in the context that they establish.
fn real_mode_words(code: &Code, starts: &BTreeSet<u64>, bound: &IndirectBound) -> RealMode {
    let mut reached = BTreeSet::new();
    let mut any_lr = BTreeSet::new();
    // A closed branch whose writer ran outside real mode can enter one
    // of these words in real mode with any LR.
    let targets: BTreeSet<u64> = bound
        .targets
        .values()
        .flatten()
        .flat_map(|&target| code.real_branch_aliases(target))
        .collect();
    let mut indirect = false;
    let mut pending: Vec<(u64, Lr)> = starts.iter().map(|&start| (start, Lr::Any)).collect();
    while let Some((at, lr)) = pending.pop() {
        if !code.holds(at) {
            continue;
        }
        let first = reached.insert(at);
        let widened = (lr == Lr::Any || targets.contains(&at)) && any_lr.insert(at);
        if !first && !widened {
            continue;
        }
        let lr = if any_lr.contains(&at) {
            Lr::Any
        } else {
            Lr::Return
        };
        for raw in code.words_at(at) {
            let after = lr.after(raw);
            let ends_real_mode = returns_from_interrupt(raw) || bound.translation_on.contains(&at);
            if flow(raw) != Flow::Stops && !ends_real_mode {
                pending.extend(
                    next_words(at)
                        .flat_map(real_forms)
                        .map(|next| (next, after)),
                );
            }
            pending.extend(
                direct_targets(code, at, raw, true)
                    .into_iter()
                    .map(|target| (target, after)),
            );
            if links(raw) {
                pending.extend(
                    next_words(at)
                        .flat_map(|next| code.real_aliases(next))
                        .map(|alias| (alias, Lr::Return)),
                );
            }
            let closed = bound.closed_branches.contains(&at) || lr.closes(raw);
            if !indirect && !closed && is_indirect_branch(raw) {
                indirect = true;
                pending.extend(real_indirect_words(code, bound).map(|word| (word, Lr::Any)));
            }
        }
        for &target in bound.targets.get(&at).into_iter().flatten() {
            pending.extend(
                code.real_branch_aliases(target)
                    .map(|alias| (alias, Lr::Any)),
            );
        }
    }
    RealMode::Words {
        words: reached,
        indirect,
    }
}

/// What LR can hold on a real-mode path, as [`real_mode_words`] follows
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lr {
    /// The return point of a real-mode call: the word after a branch
    /// that links.
    Return,
    /// Any value.
    Any,
}

impl Lr {
    /// What LR holds after the word `raw`, on its fall-through and on its
    /// taken path.
    ///
    /// An `sc`, a word that does not decode and a word that the PPE does
    /// not implement pass control to a handler before the next word, and
    /// that handler can write LR.
    ///
    /// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4 whether or not it branches.
    /// [PPC-Book1 p:81 s:3.3.13] `mtlr` copies RS into LR.
    /// [PPC-Book3 p:73 s:5.5.13] A System Call interrupt sets SRR0 to the address of the word after the `sc`.
    /// [CBE-Handbook p:739 s:A.2.4.1] An attempt to execute `popcntb`, `mcrxr` or another word that the PPE does not implement causes an illegal instruction exception.
    fn after(self, raw: u32) -> Self {
        if links(raw) {
            return Self::Return;
        }
        match crate::decode::decode(raw) {
            Ok(
                PpuInstruction::Mtlr { .. }
                | PpuInstruction::Sc { .. }
                | PpuInstruction::Popcntb { .. }
                | PpuInstruction::Mcrxr { .. }
                | PpuInstruction::PpeIllegal { .. },
            )
            | Err(_) => Self::Any,
            Ok(_) => self,
        }
    }

    /// Whether the word `raw` is a `bclr` that this LR closes.
    fn closes(self, raw: u32) -> bool {
        self == Self::Return
            && matches!(crate::decode::decode(raw), Ok(PpuInstruction::Bclr { .. }))
    }
}

/// Whether the word `raw` is an `rfid` or an `hrfid`, which fetch the
/// next word from SRR0 or HSRR0.
///
/// [PPC-Book3 p:119 s:Appendix G] `rfid` is primary opcode 19 with extended opcode 18, and `hrfid` is primary opcode 19 with extended opcode 274.
/// [PPC-Book3 p:13 s:2.3] `rfid` sets NIA to SRR0 0:61 || 0b00, and `hrfid` sets NIA to HSRR0 0:61 || 0b00.
fn returns_from_interrupt(raw: u32) -> bool {
    raw >> 26 == 19 && matches!((raw >> 1) & 0x3FF, 18 | 274)
}

/// The address that the word `raw` at `address` reaches in 64-bit mode
/// when it is a `b` or a `bc`.
fn direct_target(address: u64, raw: u32) -> Option<u64> {
    let (displacement, absolute) = match crate::decode::decode(raw) {
        Ok(PpuInstruction::B { offset, aa, .. }) => (i64::from(offset), aa),
        Ok(PpuInstruction::Bc { offset, aa, .. }) => (i64::from(offset), aa),
        _ => return None,
    };
    Some(branch_target(address, displacement, absolute))
}

/// The address that a direct branch at `address` reaches in 64-bit mode.
///
/// [PPC-Book1 p:24 s:2.4] `b` and `bc` reach CIA + EXTS(displacement), or EXTS(displacement) when AA = 1.
pub(crate) fn branch_target(address: u64, displacement: i64, absolute: bool) -> u64 {
    let base = if absolute { 0 } else { address };
    base.wrapping_add_signed(displacement)
}

/// The constant that every path to the word at `site` loads into r11,
/// or `None` when the walk cannot prove one or no path loads one.
fn resolve(
    code: &Code,
    branches: &BTreeMap<u64, Vec<u64>>,
    falls: &BTreeMap<u64, BTreeSet<u64>>,
    entries: &BTreeSet<u64>,
    site: u64,
) -> Option<u16> {
    let mut number = None;
    let mut seen = BTreeSet::from([site]);
    let mut pending = vec![site];
    let mut visited = 0;
    while let Some(at) = pending.pop() {
        if visited == HYPERCALL_WALK_LIMIT || entries.contains(&at) {
            return None;
        }
        visited += 1;
        let mut next = branches.get(&at).cloned().unwrap_or_default();
        match flow_into(code, falls, at) {
            Flow::Stops => {}
            Flow::Keeps => next
                .extend(fall_sources(falls, at).filter(|&before| may_fall_through(code, before))),
            Flow::Loads(loaded) if number.is_some_and(|earlier| earlier != loaded) => return None,
            Flow::Loads(loaded) => number = Some(loaded),
            Flow::Unknown => return None,
        }
        for address in next {
            if seen.insert(address) {
                pending.push(address);
            }
        }
    }
    number
}

/// The address of each word that falls through into the word at `at`:
/// each address of [`previous_words`], and each word that `falls` gives,
/// which [`real_fall_sources`] builds.
fn fall_sources<'a>(
    falls: &'a BTreeMap<u64, BTreeSet<u64>>,
    at: u64,
) -> impl Iterator<Item = u64> + 'a {
    previous_words(at).chain(falls.get(&at).into_iter().flatten().copied())
}

/// Whether control can fall through the word at `address` into the next
/// word.
///
/// A word whose flow is [`Flow::Stops`] cannot, so the walk does not step
/// back to it, as [`flow_into`] does not take its flow. An address that no
/// segment holds can, because the walk does not know its word.
///
/// [PPC-Book1 p:24 s:2.4] `b` sets NIA to its target in all cases, so no path falls through it.
fn may_fall_through(code: &Code, address: u64) -> bool {
    let mut words = code.words_at(address).peekable();
    words.peek().is_none() || words.any(|raw| flow(raw) != Flow::Stops)
}

/// What the word before `at` does to r11 on the path that falls through
/// it into `at`.
///
/// The words before `at` are the words that [`fall_sources`] gives. A word
/// whose flow is [`Flow::Stops`] has no path into `at`, so the walk skips
/// it. When two of the others have different flows, the walk cannot know
/// which flow runs, so the flow is unknown.
fn flow_into(code: &Code, falls: &BTreeMap<u64, BTreeSet<u64>>, at: u64) -> Flow {
    let mut flows = fall_sources(falls, at)
        .flat_map(|before| code.words_at(before))
        .map(flow)
        .filter(|&flow| flow != Flow::Stops);
    let Some(first) = flows.next() else {
        return Flow::Stops;
    };
    if flows.all(|other| other == first) {
        first
    } else {
        Flow::Unknown
    }
}

/// What the word `raw` does to r11 on the path that falls through it.
///
/// A taken branch writes no GPR, so this covers only the fall-through.
fn flow(raw: u32) -> Flow {
    let Ok(decoded) = crate::decode::decode(raw) else {
        return Flow::Unknown;
    };
    match decoded {
        PpuInstruction::B { link, .. } => after_branch(true, link),
        PpuInstruction::Bc { bo, link, .. }
        | PpuInstruction::Bclr { bo, link, .. }
        | PpuInstruction::Bcctr { bo, link, .. } => after_branch(is_unconditional(bo), link),
        PpuInstruction::Sc { .. } => Flow::Unknown,
        PpuInstruction::Addi { rt: 11, ra: 0, imm } => {
            u16::try_from(imm).map_or(Flow::Unknown, Flow::Loads)
        }
        PpuInstruction::Addi { rt: 11, .. }
        | PpuInstruction::Addis { rt: 11, .. }
        | PpuInstruction::Or { ra: 11, .. }
        | PpuInstruction::Lmw { .. }
        | PpuInstruction::Lswi { .. }
        | PpuInstruction::Lswx { .. }
        | PpuInstruction::PpeIllegal { .. }
        | PpuInstruction::PpePrivileged { .. } => Flow::Unknown,
        _ if maybe_clobbers_r11(raw) => Flow::Unknown,
        _ => Flow::Keeps,
    }
}

/// The fall-through of a branch that branches always when
/// `unconditional` is set, and that writes LR when `link` is set.
///
/// A branch that links falls through only when its callee returns, and
/// the callee may change r11.
fn after_branch(unconditional: bool, link: bool) -> Flow {
    match (unconditional, link) {
        (_, true) => Flow::Unknown,
        (true, false) => Flow::Stops,
        (false, false) => Flow::Keeps,
    }
}

#[cfg(test)]
#[path = "tests/hypercall_cfg_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/hypercall_cfg_mode32_real_forms_tests.rs"]
mod mode32_real_forms_tests;

#[cfg(test)]
#[path = "tests/hypercall_cfg_real_fall_sources_tests.rs"]
mod real_fall_sources_tests;
