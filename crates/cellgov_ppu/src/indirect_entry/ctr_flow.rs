//! What the paths to each word bring in CTR, in the GPRs that hold a copy
//! of CTR, and in the stack slots that hold one.

use std::collections::{BTreeMap, BTreeSet};

use cellgov_ps3_abi::hw::ppc_isa::PPC_BO_BIT2;
use cellgov_ps3_abi::hw::ppu_supervisor::{SPR_HSRR0, SPR_SRR0};

use super::cells::{cell_writes, read_cells, Cells};
use super::constants::{ctr_flow_spr_move, never_falls_through, GprStep, SprMove, Step, Value};
use super::fp_vector::{address_into_vector, cr_writes, vector_access, Access, VECTOR_SPAN};
use super::reach::Reach;
use super::slot_set::{Slot, SlotSet};
use super::stack_access::{r1_move, Indexed, Load, Part, StackAccess, SLOT_REACH};
use super::stack_ref::{Place, StackRef, StackRefs};
use super::toc::FunctionSteps;
use crate::caller_census::surely_written_gprs;
use crate::hypercall_cfg::{branch_target, direct_reach, next_words, Code, CodeSegment};
use crate::instruction::{spr_number, PpuInstruction};
use crate::local_cfg::falls_through;

/// Whether the word `raw` at `address` is a branch that links, other
/// than a `b` or a `bc` that links to the next word.
///
/// A `bc` that links to the next word, such as `bcl 20,31,$+4`, reaches
/// the next word on the taken and on the fall-through path, so it runs
/// no routine.
///
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
/// [PPC-Book1 p:24 s:2.4] A taken `bc` sets NIA to its target, and a `bc` sets LR whether or not it branches.
pub(super) fn calls(address: u64, raw: u32) -> bool {
    match crate::decode::decode(raw) {
        Ok(PpuInstruction::B { link, .. } | PpuInstruction::Bc { link, .. }) => {
            link && !links_to_next_word(address, raw)
        }
        Ok(PpuInstruction::Bclr { link, .. } | PpuInstruction::Bcctr { link, .. }) => link,
        _ => false,
    }
}

/// Whether the word `raw` at `address` is a `b` or a `bc` that links to
/// the next word.
pub(super) fn links_to_next_word(address: u64, raw: u32) -> bool {
    matches!(
        crate::decode::decode(raw),
        Ok(PpuInstruction::B { link: true, .. } | PpuInstruction::Bc { link: true, .. })
    ) && FunctionSteps::of(address, raw).target == address.checked_add(4)
}

/// The address of the word after each `b` or `bc` of `code` that links
/// to the next word.
fn after_next_word_links(code: &Code) -> impl Iterator<Item = u64> + '_ {
    code.segments()
        .iter()
        .flat_map(CodeSegment::addressed)
        .filter(|&(address, raw)| links_to_next_word(address, raw))
        .flat_map(|(address, _)| next_words(address))
}

/// The address of the word after each call of `code`, where its routine
/// returns.
///
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
fn after_calls(code: &Code) -> impl Iterator<Item = u64> + '_ {
    code.segments()
        .iter()
        .flat_map(CodeSegment::addressed)
        .filter(|&(address, raw)| calls(address, raw))
        .flat_map(|(address, _)| next_words(address))
}

/// What the paths to one word bring in CTR.
///
/// The default state holds no path. It is the state of a word before a
/// path reaches it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Ctr {
    /// The constants that the paths bring in CTR, by the address of the
    /// word that wrote each one.
    known: BTreeMap<u64, Value>,
    /// Whether a path brings a value that the scan cannot prove.
    lost: bool,
    /// Whether a path brings a value of a class whose words the bound
    /// names, from an `mtctr` of [`CtrWrites::ranged`].
    ///
    /// Only CTR itself holds such a value. A copy of it is lost, so a
    /// copy that a word changes cannot leave the class.
    ranged: bool,
    /// Whether a path brings a CTR that no word of the scan writes, such
    /// as a value that the code loads.
    ///
    /// The bound takes such a CTR to hold a named address, or in real
    /// mode a word of [`IndirectBound::real_named`]. So a `bcctr` of it
    /// adds no target. A step that changes it gives a value that the
    /// scan cannot prove.
    ///
    /// Only CTR itself holds such a value. The state records no copy of
    /// it.
    ///
    /// [`IndirectBound::real_named`]: super::IndirectBound::real_named
    unwritten: bool,
}

impl Ctr {
    /// CTR that no word of the scan writes.
    fn unwritten() -> Self {
        Self {
            unwritten: true,
            ..Self::default()
        }
    }

    /// CTR after the word at `by` writes the constants `value`.
    fn written(by: u64, value: Value) -> Self {
        Self {
            known: BTreeMap::from([(by, value)]),
            ..Self::default()
        }
    }

    /// CTR after a step that can leave it at any value.
    fn lost() -> Self {
        Self {
            lost: true,
            ..Self::default()
        }
    }

    /// CTR after an `mtctr` that copies a value of a class whose words
    /// the bound names.
    fn ranged() -> Self {
        Self {
            ranged: true,
            ..Self::default()
        }
    }

    /// CTR after a step that keeps no constant of it.
    ///
    /// Each of these values of a path becomes a value that the scan
    /// cannot prove:
    /// - a constant;
    /// - a value of a class;
    /// - a CTR that no word of the scan writes.
    ///
    /// A state that holds no path stays so.
    fn unproved(&self) -> Self {
        Self {
            lost: self.lost || self.ranged || self.unwritten || !self.known.is_empty(),
            ..Self::default()
        }
    }

    /// A copy of CTR in a GPR.
    ///
    /// The copy holds a value of a class as a value that the scan cannot
    /// prove.
    fn copied(&self) -> Self {
        Self {
            known: self.known.clone(),
            lost: self.lost || self.ranged,
            ..Self::default()
        }
    }

    /// A copy of CTR after a word applies `step` to each of its constants.
    ///
    /// A step that changes a constant leaves a value that the scan cannot
    /// prove, because a loop can run the step more than once.
    fn stepped(&self, step: Step) -> Self {
        let unchanged = !self.ranged
            && self
                .known
                .values()
                .all(|value| value.map(|constant| step.apply(constant)) == *value);
        if unchanged {
            self.clone()
        } else {
            self.unproved()
        }
    }

    /// A copy of CTR after `part` changes each of its constants.
    ///
    /// The change is not a step of a loop, so each constant stays a
    /// constant.
    fn part(&self, part: impl Fn(u64) -> u64) -> Self {
        Self {
            known: self
                .known
                .iter()
                .map(|(&by, value)| (by, value.map(&part)))
                .collect(),
            lost: self.lost || self.ranged,
            ..Self::default()
        }
    }

    /// CTR after the word at `by` copies this copy of CTR back into CTR.
    ///
    /// The result records the word at `by` as the word that wrote each
    /// constant.
    fn rewritten(&self, by: u64) -> Self {
        let known = self
            .known
            .values()
            .cloned()
            .reduce(|one, two| one.union(&two));
        Self {
            known: known
                .map(|value| BTreeMap::from([(by, value)]))
                .unwrap_or_default(),
            lost: self.lost,
            ranged: self.ranged,
            unwritten: self.unwritten,
        }
    }

    /// Joins `other` into `self`, and returns whether `self` changed.
    fn join(&mut self, other: &Self) -> bool {
        let changed = (other.lost && !self.lost)
            || (other.ranged && !self.ranged)
            || (other.unwritten && !self.unwritten);
        self.lost |= other.lost;
        self.ranged |= other.ranged;
        self.unwritten |= other.unwritten;
        join_known(&mut self.known, &other.known) || changed
    }
}

/// The constants of one copy of CTR, by the address of the word that
/// wrote each one.
type Known = BTreeMap<u64, Value>;

/// Joins the constants `other` into `own`, and returns whether `own`
/// changed.
fn join_known(own: &mut Known, other: &Known) -> bool {
    let mut changed = false;
    for (&by, value) in other {
        match own.get_mut(&by) {
            Some(held) if held.holds_all(value) => {}
            Some(held) => {
                *held = held.clone().union(value);
                changed = true;
            }
            None => {
                own.insert(by, value.clone());
                changed = true;
            }
        }
    }
    changed
}

/// The mask with bit `n` set for GPR `n`.
fn bit(gpr: u8) -> u32 {
    1u32.checked_shl(u32::from(gpr)).unwrap_or(0)
}

/// What the paths bring in the GPRs that hold a copy of CTR.
///
/// A GPR with no entry in `known` and no bit in `lost` holds no copy that
/// the state records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct GprCopies {
    /// The constants of each copy that holds one, by GPR number.
    known: BTreeMap<u8, Known>,
    /// Each GPR whose copy can hold a value that the scan cannot prove,
    /// as bit `n` for GPR `n`.
    lost: u32,
}

impl GprCopies {
    /// The copy in `gpr`, or `None` when the GPR holds no copy.
    fn get(&self, gpr: u8) -> Option<Ctr> {
        let lost = self.lost & bit(gpr) != 0;
        let known = self.known.get(&gpr);
        (lost || known.is_some()).then(|| Ctr {
            known: known.cloned().unwrap_or_default(),
            lost,
            ..Ctr::default()
        })
    }

    /// The GPRs that hold a copy, as a mask with bit `n` set for GPR `n`.
    fn mask(&self) -> u32 {
        self.known
            .keys()
            .fold(self.lost, |gprs, &gpr| gprs | bit(gpr))
    }

    /// Puts `copy` into `gpr` in place of the copy there.
    fn set(&mut self, gpr: u8, copy: Ctr) {
        if copy.known.is_empty() {
            self.known.remove(&gpr);
        } else {
            self.known.insert(gpr, copy.known);
        }
        if copy.lost {
            self.lost |= bit(gpr);
        } else {
            self.lost &= !bit(gpr);
        }
    }

    /// Joins `copy` into the copy in `gpr`.
    fn join_at(&mut self, gpr: u8, copy: &Ctr) {
        if copy.lost {
            self.lost |= bit(gpr);
        }
        if !copy.known.is_empty() {
            join_known(self.known.entry(gpr).or_default(), &copy.known);
        }
    }

    /// Removes the copy of each GPR in the mask `written`.
    fn remove(&mut self, written: u32) {
        self.known.retain(|&gpr, _| written & bit(gpr) == 0);
        self.lost &= !written;
    }

    /// Joins `other` into `self`, and returns whether `self` changed.
    fn join(&mut self, other: &Self) -> bool {
        let mut changed = other.lost & !self.lost != 0;
        self.lost |= other.lost;
        for (&gpr, known) in &other.known {
            changed |= join_known(self.known.entry(gpr).or_default(), known);
        }
        changed
    }
}

/// What the paths bring in the stack slots that hold a copy of CTR or a
/// part of one.
///
/// A slot with no entry in `known` that is not in `lost` holds no copy
/// that the state records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct SlotCopies {
    /// The constants of each copy that holds one, by slot.
    known: BTreeMap<Slot, Known>,
    /// Each slot whose copy can hold a value that the scan cannot prove.
    lost: SlotSet,
}

impl SlotCopies {
    /// The slots that hold a copy.
    fn slots(&self) -> SlotSet {
        let mut slots = SlotSet::of(self.known.keys().copied());
        slots.join(&self.lost);
        slots
    }

    /// Joins `other` into `self`, and returns whether `self` changed.
    fn join(&mut self, other: &Self) -> bool {
        let mut changed = self.lost.join(&other.lost);
        for (&slot, known) in &other.known {
            changed |= join_known(self.known.entry(slot).or_default(), known);
        }
        changed
    }

    /// The copy that a load of `slot` gets from the slots that hold a
    /// copy, and that `load` extends to 64 bits.
    ///
    /// A load whose bytes all lie in one slot gets the part of the copy
    /// there. A load that reads some bytes of a slot and some other bytes
    /// gets a value that the scan cannot prove.
    ///
    /// [CBE-Handbook p:45 s:1.3.3] The CBE processor stores the most-significant byte at the lowest address.
    fn loaded(&self, (offset, width): Slot, load: Load) -> Ctr {
        let end = offset + i64::from(width);
        let mut loaded = Ctr::default();
        for (&(held, held_width), known) in &self.known {
            let held_end = held + i64::from(held_width);
            if end <= held || held_end <= offset {
                continue;
            }
            if held <= offset && end <= held_end {
                let shift = 8 * (held_end - end);
                let part = known
                    .iter()
                    .map(|(&by, value)| (by, value.map(|value| load.extend(value >> shift, width))))
                    .collect();
                join_known(&mut loaded.known, &part);
            } else {
                loaded.lost = true;
            }
        }
        loaded.lost |= self.lost.overlaps(offset, end);
        loaded
    }

    /// Whether a byte of `slot` holds a byte of a copy.
    fn holds_copy(&self, (offset, width): Slot) -> bool {
        let end = offset + i64::from(width);
        self.lost.overlaps(offset, end)
            || self
                .known
                .keys()
                .any(|&(held, held_width)| held < end && offset < held + i64::from(held_width))
    }

    /// Writes some bytes of `slot`, which the flow cannot place, with a
    /// copy that the scan cannot prove when `lost` is set.
    ///
    /// The store removes no slot, because the flow cannot tell which bytes
    /// it writes. Each slot with constants that it can write a byte of then
    /// holds a copy that the scan cannot prove.
    fn store_within(&mut self, (offset, width): Slot, lost: bool) {
        let end = offset + i64::from(width);
        let mut written = Vec::new();
        self.known.retain(|&(held, held_width), _| {
            let apart = end <= held || held + i64::from(held_width) <= offset;
            if !apart {
                written.push((held, held_width));
            }
            apart
        });
        for slot in written {
            self.lost.insert(slot);
        }
        if lost {
            self.lost.insert((offset, width));
        }
    }

    /// Writes `slot` with `copy`, or with a value that holds no copy when
    /// `copy` is `None`.
    ///
    /// The store removes each slot that it writes in full. A slot that it
    /// writes in part holds a value that the scan cannot prove. The new
    /// slot holds the low-order bytes of `copy`.
    ///
    /// [PPC-Book1 p:42 s:3.3.3] `stw` stores RS 32:63 into the word at EA.
    /// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
    fn store(&mut self, (offset, width): Slot, copy: Option<&Ctr>) {
        let end = offset + i64::from(width);
        let mut part_written = Vec::new();
        self.known.retain(|&(held, held_width), _| {
            let held_end = held + i64::from(held_width);
            if end <= held || held_end <= offset {
                return true;
            }
            if held < offset || end < held_end {
                part_written.push((held, held_width));
            }
            false
        });
        self.lost = self.lost.without_inside(offset, end);
        for slot in part_written {
            self.lost.insert(slot);
        }
        if let Some(copy) = copy {
            let low = copy.part(|value| Load::Zero.extend(value, width));
            if low.lost {
                self.lost.insert((offset, width));
            }
            if !low.known.is_empty() {
                self.known.insert((offset, width), low.known);
            }
        }
    }

    /// Whether a slot holds a copy.
    fn hold_any(&self) -> bool {
        !self.known.is_empty() || !self.lost.is_empty()
    }

    /// Writes bytes that the flow cannot place, with a copy that the scan
    /// cannot prove when `lost` is set.
    ///
    /// Each slot with constants then holds a copy that the scan cannot
    /// prove. A copy that the store writes makes each byte of the stack
    /// hold a copy that the scan cannot prove.
    fn store_unplaced(&mut self, lost: bool) {
        for slot in std::mem::take(&mut self.known).into_keys() {
            self.lost.insert(slot);
        }
        if lost {
            self.lost = SlotSet::bytes(&SLOT_REACH);
        }
    }

    /// The copies after a word writes r1 with a value that the flow cannot
    /// place.
    ///
    /// A copy that a slot held can then lie at any offset from r1, so
    /// each byte of the stack holds a copy that the scan cannot prove.
    fn unprovable(&self) -> Self {
        Self {
            known: BTreeMap::new(),
            lost: if self.hold_any() {
                SlotSet::bytes(&SLOT_REACH)
            } else {
                SlotSet::default()
            },
        }
    }

    /// The copies after r1 moves by `by`.
    ///
    /// A copy in a slot that the move takes out of [`SLOT_REACH`] can come
    /// back with a later move. So the flow keeps it as a copy that the
    /// scan cannot prove, in the slots from the end of the reach on that
    /// side, as [`SlotSet::moved_open`] gives.
    fn moved(&self, by: i64) -> Self {
        let mut lost = self.lost.clone();
        let mut known = BTreeMap::new();
        for (&(offset, width), constants) in &self.known {
            match offset
                .checked_sub(by)
                .filter(|offset| SLOT_REACH.contains(offset))
            {
                Some(offset) => {
                    known.insert((offset, width), constants.clone());
                }
                None => lost.insert((offset, width)),
            }
        }
        Self {
            known,
            lost: lost.moved_open(by, &SLOT_REACH),
        }
    }
}

/// What the paths to one word bring in CTR and in the registers and stack
/// slots that hold a copy of CTR.
///
/// A copy that the scan cannot prove is a bit of a mask or a slot of a
/// [`SlotSet`], with no entry of its own. So a state that holds such a
/// copy in each slot of [`SLOT_REACH`] stays small. The states of two
/// words that get the same lost slots can share one [`SlotSet`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CtrState {
    ctr: Ctr,
    copies: GprCopies,
    slots: SlotCopies,
    /// The copy of CTR in LR.
    lr: Ctr,
    /// The copy of CTR in SRR0, which an `rfid` branches to.
    srr0: Ctr,
    /// The copy of CTR in HSRR0, which an `hrfid` branches to.
    hsrr0: Ctr,
    /// The cells of CR, XER and the SPRs of [`ctr_flow_spr_move`] that can
    /// hold a part of a copy.
    ///
    /// A move out of a register takes the cells that it reads. A move can
    /// take only a part of the value, so a move out gives a copy that the
    /// scan cannot prove. A cell keeps no constant, so a copy with
    /// constants that the scan knows also sets it.
    moved: Cells,
    /// Whether an FPR, a VR, FPSCR or VSCR can hold a part of a copy.
    ///
    /// One mark covers each of these registers and keeps no constant. So a
    /// store of any FPR or VR writes a copy that the scan cannot prove.
    fp_vector: bool,
    /// The GPRs and the stack doublewords that can hold an address in the
    /// stack, which place a load or a store through another base than r1.
    stack: StackRefs,
}

impl CtrState {
    /// A state with no CTR, and a copy that the scan cannot prove in each
    /// GPR of `gprs` and each slot of `slots`.
    ///
    /// `gprs` is a mask with bit `n` set for GPR `n`.
    fn lost_copies(gprs: u32, slots: &SlotSet) -> Self {
        Self {
            ctr: Ctr::default(),
            copies: GprCopies {
                known: BTreeMap::new(),
                lost: gprs,
            },
            slots: SlotCopies {
                known: BTreeMap::new(),
                lost: slots.clone(),
            },
            ..Self::default()
        }
    }

    /// Joins `other` into `self`, and returns whether `self` changed.
    fn join(&mut self, other: &Self) -> bool {
        let ctr = self.ctr.join(&other.ctr);
        let copies = self.copies.join(&other.copies);
        let lr = self.lr.join(&other.lr);
        let srrs = self.join_srrs(other);
        let moved = !other.moved.without(self.moved).is_empty();
        self.moved = self.moved.union(other.moved);
        let fp_vector = other.fp_vector && !self.fp_vector;
        self.fp_vector |= other.fp_vector;
        let stack = self.stack.join(&other.stack);
        self.slots.join(&other.slots) || ctr || copies || lr || srrs || moved || fp_vector || stack
    }

    /// Joins the copies in SRR0 and HSRR0 of `other` into `self`, and
    /// returns whether `self` changed.
    fn join_srrs(&mut self, other: &Self) -> bool {
        let srr0 = self.srr0.join(&other.srr0);
        let hsrr0 = self.hsrr0.join(&other.hsrr0);
        srr0 || hsrr0
    }

    /// The copies in the registers and in the stack slots after the word
    /// `decoded`, with no CTR.
    ///
    /// These words copy CTR or a copy into a GPR:
    /// - `mfctr`, which copies CTR;
    /// - `mflr`, which copies the copy in LR;
    /// - a word that the scan follows a constant through, from a GPR
    ///   that holds a copy;
    /// - a move out of CR, XER or an SPR, as [`Self::moved_out`] gives;
    /// - a load from the stack, as [`Self::memory_step`] gives.
    ///
    /// Each other word that surely writes a GPR removes its copy. A word can
    /// also copy into a GPR that it does not surely write, such as an
    /// invalid form of a load. That word joins the copy into the copy of
    /// the GPR. A store into the stack writes the slots, as
    /// [`Self::memory_step`] gives. A word that writes r1 with an address
    /// that the flow places moves each slot, as [`Self::r1_after`] gives.
    /// After each other word that surely writes r1, a slot that held a
    /// copy can lie at any offset, as [`SlotCopies::unprovable`] gives.
    /// [`Self::lr_after`] gives LR, [`Self::srr_after`] gives SRR0 and
    /// HSRR0, and [`Self::moved_after`] gives the cells.
    ///
    /// These words set the mark of the FPRs and the VRs:
    /// - a floating-point or vector load that reads a byte of a slot that
    ///   holds a copy;
    /// - a vector word that places bits of its EA into a VR, when a GPR of
    ///   the EA holds a copy.
    ///
    /// No word clears the mark. A floating-point or vector store writes a
    /// copy that the scan cannot prove while the mark is set, and else a
    /// value that holds no copy.
    ///
    /// [PPC-Book1 p:82 s:3.3.13] `mflr` and `mfctr`, forms of `mfspr`, copy LR or CTR into RT.
    fn after(&self, decoded: &PpuInstruction) -> Self {
        let mut copied: Vec<(u8, Ctr)> = match *decoded {
            PpuInstruction::Mfctr { rt } => vec![(rt, self.ctr.copied())],
            PpuInstruction::Mflr { rt } => vec![(rt, self.lr.clone())],
            _ => match GprStep::of(*decoded) {
                Some(step) => step
                    .source
                    .and_then(|source| self.copies.get(source))
                    .map(|copy| (step.rt, copy.stepped(step.step)))
                    .into_iter()
                    .collect(),
                None => self.moved_out(decoded).into_iter().collect(),
            },
        };
        let mut slots = self.slots.clone();
        let mut stack = self.stack.clone();
        let memory = self.memory_step(decoded, &mut slots, &mut stack, &mut copied);
        let fp_vector = self.fp_vector
            || address_into_vector(decoded) & self.copies.mask() != 0
            || memory.fp_vector;
        let written = surely_written_gprs(decoded);
        let mut copies = self.copies.clone();
        copies.remove(written);
        for (gpr, copy) in copied {
            if copy == Ctr::default() {
                continue;
            }
            if written & bit(gpr) == 0 {
                copies.join_at(gpr, &copy);
            } else {
                copies.set(gpr, copy);
            }
        }
        let r1 = self.r1_after(decoded, memory.loaded);
        stack.written(decoded, memory.loaded, memory.update);
        if written & 1 << 1 != 0 {
            match r1 {
                Some(by) => {
                    slots = slots.moved(by);
                    stack.moved(by);
                }
                None => {
                    slots = slots.unprovable();
                    stack.unprovable();
                }
            }
        }
        Self {
            ctr: Ctr::default(),
            copies,
            slots,
            lr: self.lr_after(decoded),
            srr0: self.srr_after(decoded, SPR_SRR0, &self.srr0),
            hsrr0: self.srr_after(decoded, SPR_HSRR0, &self.hsrr0),
            moved: self.moved_after(decoded),
            fp_vector,
            stack,
        }
    }

    /// The constant that the word `decoded` adds to r1, when it writes r1
    /// with an address that the flow places.
    ///
    /// `loaded` holds what a load of eight bytes gives its GPR. These words
    /// write such an address:
    /// - a word that moves r1 by a constant, as [`r1_move`] gives;
    /// - a step of a GPR that holds r1 plus a constant, such as
    ///   `mr r1,r31` or `addi r1,r31,N`;
    /// - a load of a doubleword that holds r1 plus a constant, such as
    ///   the back chain `ld r1,0(r1)`.
    ///
    /// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
    fn r1_after(&self, decoded: &PpuInstruction, loaded: Option<(u8, StackRef)>) -> Option<i64> {
        if let Some(by) = r1_move(decoded, StackAccess::of(decoded).as_ref()) {
            return Some(by);
        }
        let value = match (GprStep::of(*decoded), *decoded) {
            (
                Some(GprStep {
                    rt: 1,
                    source: Some(source),
                    step,
                }),
                _,
            ) => match step {
                Step::Add(by) => self.stack.gpr(source).added(by),
                step if step.keeps_value() => self.stack.gpr(source),
                _ => return None,
            },
            (_, PpuInstruction::Mr { ra: 1, rs }) => self.stack.gpr(rs),
            _ => loaded.filter(|&(gpr, _)| gpr == 1)?.1,
        };
        value.exact()
    }

    /// Steps the slots and the stack doublewords through the load or the
    /// store of `decoded`, and adds to `copied` the copy that a load gives
    /// each GPR.
    ///
    /// [`StackRefs::place`] places the EA, and [`Self::access_step`] steps
    /// the slots. An access through a base that holds no address in the
    /// stack reaches no slot. These words can reach any byte of a block:
    /// - a vector load or store, as [`VECTOR_SPAN`] gives;
    /// - a `dcbz`, which writes no copy;
    /// - an `lswx` or an `stswx`, whose bytes the flow cannot place.
    ///
    /// [PPC-Book1 p:48 s:3.3.6] `lswx` loads the number of bytes that XER 57:63 gives, from EA = (RA|0) + (RB).
    /// [PPC-Book1 p:49 s:3.3.6] `stswx` stores the number of bytes that XER 57:63 gives, at EA = (RA|0) + (RB).
    /// [PPC-Book2 p:20 s:3.2] `dcbz` sets each byte of the block that holds the byte at EA to 0.
    fn memory_step(
        &self,
        decoded: &PpuInstruction,
        slots: &mut SlotCopies,
        stack: &mut StackRefs,
        copied: &mut Vec<(u8, Ctr)>,
    ) -> MemoryStep {
        let mut step = MemoryStep::default();
        if let Some((ra, access)) = StackAccess::displaced(decoded) {
            let Some(place) = self.stack.place(ra, None) else {
                return step;
            };
            step.fp_vector = self.access_step(&access, place, false, slots, copied);
            step.loaded = self.stack_ref_step(&access, place, false, stack);
            if let (Some(by), true) = (access.moves_r1, ra != 1) {
                step.update = Some((ra, self.stack.gpr(ra).added(by)));
            }
            return step;
        }
        if let Some(indexed) = Indexed::of(decoded) {
            let Some(place) = self.stack.place(indexed.ra, Some(indexed.rb)) else {
                return step;
            };
            // [PPC-Book2 p:25 s:3.3] `stwcx.` and `stdcx.` store only while a reservation holds, and otherwise leave storage as it was.
            let place = match (decoded, place) {
                (
                    PpuInstruction::Stwcx { .. } | PpuInstruction::Stdcx { .. },
                    Place::At { by, .. },
                ) => Place::At { by, surely: false },
                _ => place,
            };
            let (access, reversed) = (&indexed.access, indexed.reversed);
            step.fp_vector = self.access_step(access, place, reversed, slots, copied);
            step.loaded = self.stack_ref_step(access, place, reversed, stack);
            return step;
        }
        let (block, load, ra, rb) = match *decoded {
            PpuInstruction::Dcbz { ra, rb } => (Some((-127, 255)), Load::None, ra, rb),
            PpuInstruction::Lswx { ra, rb, .. } => (None, Load::Zero, ra, rb),
            PpuInstruction::Stswx { ra, rb, .. } => (None, Load::None, ra, rb),
            _ => match vector_access(decoded) {
                Some((access, ra, rb)) => {
                    let load = match access {
                        Access::Load => Load::Zero,
                        Access::Store => Load::None,
                    };
                    (Some(VECTOR_SPAN), load, ra, rb)
                }
                None => return step,
            },
        };
        let Some(place) = self.stack.place(ra, Some(rb)) else {
            return step;
        };
        let lost = match decoded {
            PpuInstruction::Dcbz { .. } => false,
            PpuInstruction::Lswx { .. } | PpuInstruction::Stswx { .. } => self.copies.mask() != 0,
            _ => self.fp_vector,
        };
        let span = match (place, block) {
            (Place::At { by, .. }, Some((offset, width))) => Some((offset + by, width)),
            _ => None,
        };
        if load == Load::None {
            block_store(span, lost, slots, stack);
            return step;
        }
        let reads = match span {
            Some(span) => self.slots.holds_copy(span),
            None => self.slots.hold_any(),
        };
        if !matches!(decoded, PpuInstruction::Lswx { .. }) {
            step.fp_vector = reads;
        } else if reads {
            copied.extend((0..32).map(|gpr| (gpr, Ctr::lost())));
        }
        step
    }

    /// The copy that `decoded` gives a GPR when it moves a cell that holds
    /// a copy out of CR, XER or an SPR of [`ctr_flow_spr_move`], or `None`
    /// for any other word.
    ///
    /// The copy is one that the scan cannot prove. A word that computes a
    /// GPR from a copy gives no copy, so it drops a copy that the scan
    /// cannot prove. The flow keeps no such result, because the return
    /// injection would put it after every call of the kernel.
    fn moved_out(&self, decoded: &PpuInstruction) -> Option<(u8, Ctr)> {
        match ctr_flow_spr_move(decoded) {
            Some(SprMove::OutOf(rt)) if self.moved.meets(read_cells(decoded)) => {
                Some((rt, Ctr::lost()))
            }
            _ => None,
        }
    }

    /// The copy of CTR in LR after the word `decoded`.
    ///
    /// An `mtlr` puts the copy of its GPR into LR, or no copy. A branch
    /// that links writes the address of the next word into LR, so LR then
    /// holds no copy.
    ///
    /// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr`, forms of `mtspr`, copy RS into LR or CTR.
    /// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
    fn lr_after(&self, decoded: &PpuInstruction) -> Ctr {
        match *decoded {
            PpuInstruction::Mtlr { rs } => self.copies.get(rs).unwrap_or_default(),
            PpuInstruction::B { link: true, .. }
            | PpuInstruction::Bc { link: true, .. }
            | PpuInstruction::Bclr { link: true, .. }
            | PpuInstruction::Bcctr { link: true, .. } => Ctr::default(),
            _ => self.lr.clone(),
        }
    }

    /// The copy of CTR in the SPR `spr` after the word `decoded`, where
    /// `copy` is the copy in it before the word.
    ///
    /// An `mtspr` of `spr` puts the copy of its GPR into it, or no copy.
    /// No other word writes a copy into it. An interrupt writes an
    /// address into SRR0 or HSRR0, but the flow keeps the copy there,
    /// which can only add lost targets.
    ///
    /// [PPC-Book3 p:19 s:3.4] `mtspr` is primary opcode 31 with extended opcode 467, RS in bits 6:10 and the SPR number in bits 11:20 with its halves swapped.
    fn srr_after(&self, decoded: &PpuInstruction, spr: u16, copy: &Ctr) -> Ctr {
        match *decoded {
            PpuInstruction::PpePrivileged { raw }
                if raw >> 26 == 31 && (raw >> 1) & 0x3FF == 467 && spr_number(raw) == spr =>
            {
                let rs = ((raw >> 21) & 0x1F) as u8;
                self.copies.get(rs).unwrap_or_default()
            }
            _ => copy.clone(),
        }
    }

    /// The cells that hold a copy after the word `decoded`.
    ///
    /// Each write of [`cell_writes`] sets its cells when it reads a GPR
    /// that holds a copy, or a cell that holds one. A write of each bit
    /// of a cell from no copy clears the cell.
    ///
    /// A copy with constants that the scan knows also sets a cell. The
    /// image need not name such a constant, so the bound does not hold it
    /// as an entry. An example is a part of CTR that a load gets again
    /// from the stack.
    ///
    /// While the mark of the FPRs and the VRs is set, each CR field that a
    /// word sets from these registers, as [`cr_writes`] gives, also holds
    /// a copy. A write of such a field clears no cell.
    ///
    /// [PPC-Book1 p:81 s:3.3.13] `mtspr` copies RS into the SPR that its SPR field names.
    fn moved_after(&self, decoded: &PpuInstruction) -> Cells {
        let copies = self.copies.mask();
        let moved = cell_writes(decoded, ctr_flow_spr_move(decoded))
            .iter()
            .fold(self.moved, |moved, write| {
                let set = write.gprs & copies != 0 || self.moved.meets(write.from);
                moved.written(write, set)
            });
        if self.fp_vector {
            moved.union(cr_writes(decoded))
        } else {
            moved
        }
    }

    /// Writes into `slots` each slot that the store `access` writes at
    /// `place`, or adds to `copied` the copy that the load `access` gives
    /// each GPR.
    ///
    /// Returns whether a floating-point load reads a byte of a copy. A
    /// floating-point store writes a copy that the scan cannot prove while
    /// the mark of the FPRs and the VRs is set. A word that reverses its
    /// bytes, as `reversed` gives, moves a copy as one that the scan cannot
    /// prove.
    ///
    /// These accesses write a slot as [`SlotCopies::store_within`] gives:
    /// - a store at a place that it reaches only on some paths;
    /// - a store whose base can also hold an address out of the stack.
    ///
    /// An access that the flow cannot place steps as
    /// [`Self::unplaced_step`] gives. So does an access with a slot that
    /// starts out of [`SLOT_REACH`], such as one through a base near an
    /// end of the reach. A move of r1 keeps no slot out of the reach at
    /// its offset, so the flow keeps no slot there that a later access
    /// could find.
    fn access_step(
        &self,
        access: &StackAccess,
        place: Place,
        reversed: bool,
        slots: &mut SlotCopies,
        copied: &mut Vec<(u8, Ctr)>,
    ) -> bool {
        let Place::At { by, surely } = place else {
            return self.unplaced_step(access, slots, copied);
        };
        if access
            .parts
            .iter()
            .any(|part| !SLOT_REACH.contains(&(part.slot.0 + by)))
        {
            return self.unplaced_step(access, slots, copied);
        }
        let mut fp_vector = false;
        let store = |slots: &mut SlotCopies, slot: Slot, copy: Option<Ctr>| {
            if surely {
                slots.store(slot, copy.as_ref());
            } else {
                slots.store_within(slot, copy.is_some());
            }
        };
        for part in &access.parts {
            let slot = (part.slot.0 + by, part.slot.1);
            match (part.gpr, access.load) {
                (None, Load::None) => store(slots, slot, self.fp_vector.then(Ctr::lost)),
                (None, _) => fp_vector |= self.slots.holds_copy(slot),
                (Some(gpr), Load::None) => {
                    let copy = self.copies.get(gpr).map(|copy| {
                        if reversed {
                            Ctr::lost()
                        } else {
                            part.stored(copy)
                        }
                    });
                    store(slots, slot, copy);
                }
                (Some(gpr), load) => {
                    let loaded = part.loaded(self.slots.loaded(slot, load));
                    let loaded = if reversed && loaded != Ctr::default() {
                        Ctr::lost()
                    } else {
                        loaded
                    };
                    copied.push((gpr, loaded));
                }
            }
        }
        fp_vector
    }

    /// Steps `slots` through the access `access` at an offset that the
    /// flow cannot place, and adds to `copied` the copy that a load gives
    /// each GPR.
    ///
    /// A load gets a copy that the scan cannot prove when a slot holds a
    /// copy. A store writes such a copy when its register holds a copy, as
    /// [`SlotCopies::store_unplaced`] gives. Returns whether a
    /// floating-point load can read a byte of a copy.
    fn unplaced_step(
        &self,
        access: &StackAccess,
        slots: &mut SlotCopies,
        copied: &mut Vec<(u8, Ctr)>,
    ) -> bool {
        let held = self.slots.hold_any();
        let mut fp_vector = false;
        for part in &access.parts {
            match (part.gpr, access.load) {
                (None, Load::None) => slots.store_unplaced(self.fp_vector),
                (None, _) => fp_vector |= held,
                (Some(gpr), Load::None) => slots.store_unplaced(self.copies.get(gpr).is_some()),
                (Some(gpr), _) if held => copied.push((gpr, Ctr::lost())),
                (Some(_), _) => {}
            }
        }
        fp_vector
    }

    /// Steps `stack` through the access `access` at `place`, and returns
    /// what a load of eight bytes gives its GPR.
    ///
    /// A store of all eight bytes of a GPR keeps the address that the GPR
    /// holds. Each other store keeps none.
    fn stack_ref_step(
        &self,
        access: &StackAccess,
        place: Place,
        reversed: bool,
        stack: &mut StackRefs,
    ) -> Option<(u8, StackRef)> {
        let mut loaded = None;
        for part in &access.parts {
            let (offset, width) = part.slot;
            let whole = width == 8 && part.shift == 0 && !reversed;
            match (part.gpr, access.load) {
                (gpr, Load::None) => {
                    let stored = gpr
                        .filter(|_| whole)
                        .map(|gpr| self.stack.gpr(gpr))
                        .unwrap_or_default();
                    stack.store(place, offset, width, stored);
                }
                (Some(gpr), _) if whole => loaded = Some((gpr, self.stack.loaded(place, offset))),
                _ => {}
            }
        }
        loaded
    }
}

/// What the load or the store of a word does, as [`CtrState::memory_step`]
/// gives it.
#[derive(Debug, Default)]
struct MemoryStep {
    /// Whether a floating-point or vector load reads a byte of a copy.
    fp_vector: bool,
    /// The GPR that a load of eight bytes writes, with what it gets.
    loaded: Option<(u8, StackRef)>,
    /// The RA that an update form with a displacement writes, with the
    /// address that it gets.
    update: Option<(u8, StackRef)>,
}

/// The registers and the stack slots that hold a copy at a return, which
/// the flow injects into the word after each call.
#[derive(Debug, Default)]
struct Returned {
    /// The GPRs that hold a copy, as a mask with bit `n` set for GPR `n`.
    gprs: u32,
    /// The slots that hold a copy, as [`SlotSet::widened`] gives them.
    slots: SlotSet,
    /// Whether LR holds a copy.
    lr: bool,
    /// Whether SRR0 holds a copy.
    srr0: bool,
    /// Whether HSRR0 holds a copy.
    hsrr0: bool,
    /// The cells of [`CtrState::moved`] that hold a copy.
    moved: Cells,
    /// Whether the mark of [`CtrState::fp_vector`] is set.
    fp_vector: bool,
}

impl Returned {
    /// Adds the registers and the slots that hold a copy in `brought`, the
    /// state of a return, and returns whether the set grew.
    fn grow(&mut self, brought: &CtrState) -> bool {
        let gprs = brought.copies.mask();
        let slots = brought.slots.slots();
        let lr = brought.lr != Ctr::default();
        let srr0 = brought.srr0 != Ctr::default();
        let hsrr0 = brought.hsrr0 != Ctr::default();
        let grew = gprs & !self.gprs != 0
            || !slots.is_subset(&self.slots)
            || (lr && !self.lr)
            || (srr0 && !self.srr0)
            || (hsrr0 && !self.hsrr0)
            || !brought.moved.without(self.moved).is_empty()
            || (brought.fp_vector && !self.fp_vector);
        if grew {
            self.gprs |= gprs;
            self.slots = self.slots.widened(&slots, &SLOT_REACH);
            self.lr |= lr;
            self.srr0 |= srr0;
            self.hsrr0 |= hsrr0;
            self.moved = self.moved.union(brought.moved);
            self.fp_vector |= brought.fp_vector;
        }
        grew
    }

    /// A state with no CTR, and a copy that the scan cannot prove in each
    /// register and slot of the set.
    fn lost_copies(&self) -> CtrState {
        CtrState {
            lr: if self.lr { Ctr::lost() } else { Ctr::default() },
            srr0: if self.srr0 {
                Ctr::lost()
            } else {
                Ctr::default()
            },
            hsrr0: if self.hsrr0 {
                Ctr::lost()
            } else {
                Ctr::default()
            },
            moved: self.moved,
            fp_vector: self.fp_vector,
            ..CtrState::lost_copies(self.gprs, &self.slots)
        }
    }
}

/// Writes into `slots` and `stack` a store that can reach any byte of the
/// slot `span`, or any byte that the flow cannot place when `span` is
/// `None`.
///
/// The store writes a copy that the scan cannot prove when `lost` is set,
/// and no address in the stack.
fn block_store(span: Option<Slot>, lost: bool, slots: &mut SlotCopies, stack: &mut StackRefs) {
    match span {
        Some(span) => {
            slots.store_within(span, lost);
            let place = Place::At {
                by: span.0,
                surely: false,
            };
            stack.store(place, 0, span.1, StackRef::default());
        }
        None => {
            slots.store_unplaced(lost);
            stack.store(Place::Unplaced, 0, 1, StackRef::default());
        }
    }
}

impl Part {
    /// The bytes that a store of the copy `copy` in the GPR writes, as
    /// the low-order bytes of a copy.
    fn stored(&self, copy: Ctr) -> Ctr {
        if self.shift == 0 {
            copy
        } else {
            copy.part(|value| value >> self.shift)
        }
    }

    /// The GPR after a load puts the bytes `loaded` into it.
    ///
    /// `loaded` holds the bytes as the low-order bytes of a copy.
    fn loaded(&self, loaded: Ctr) -> Ctr {
        if self.shift == 0 {
            loaded
        } else {
            loaded.part(|value| value << self.shift)
        }
    }
}

/// What the paths to each word of the code bring in CTR.
///
/// A path goes from a word to these words:
/// - the next word, when the word can fall through;
/// - each word at the real address of the target of a direct branch
///   that is not a call;
/// - from a return, each word at the real address of the word after a
///   `b` or a `bc` that links to the next word.
///
/// A return is a `bclr` or a `bcctr` that does not link, as
/// [`CtrFlow::returned`] gives.
///
/// The flow does not follow CTR or a copy of it to these words:
/// - the first word of the routine that a call runs;
/// - the target of an indirect branch, an `rfid` or an interrupt.
///
/// A path to one of these words brings a CTR that no word of the scan
/// writes, which the bound takes to hold a named address. So each such
/// word, and each word that [`Reach::started`] gives, starts a path with
/// that CTR. The word after a call gets a CTR that the scan cannot
/// prove. The word after an `sc` with LEV = 1 gets the CTR before the
/// `sc` and also a CTR that the scan cannot prove, because lv1 can write
/// CTR. The word after each other `sc` gets the CTR before the `sc`.
///
/// A `b` or a `bc` that links to the next word calls no routine, so the
/// next word gets the CTR before the branch. A return can reach that
/// word later with another CTR, so that word also gets what each return
/// brings.
///
/// The flow also follows each copy of CTR in a GPR on the same paths. An
/// `mtctr` of a GPR that holds a copy puts the copy back into CTR, so a
/// CTR that the scan cannot prove stays so through the copy.
///
/// The flow also follows each copy through these registers and slots, as
/// [`CtrState::after`] gives:
/// - a stack slot at a constant offset from r1, which a load or a store
///   through r1 or through a GPR that holds r1 plus a constant reaches;
/// - LR, from an `mtlr` into a `bclr` or an `mflr`;
/// - SRR0 and HSRR0, from an `mtspr` into an `rfid` or an `hrfid`;
/// - the cells of CR, XER and the SPRs of [`ctr_flow_spr_move`], which
///   keep each copy as one that the scan cannot prove;
/// - one mark for the FPRs, the VRs, FPSCR and VSCR, which also keeps
///   each copy as one that the scan cannot prove.
///
/// The word after a call gets these copies:
/// - each copy before the call, because its routine can return the
///   register or the slot unchanged;
/// - a copy of a CTR that the scan cannot prove, in each register and
///   slot that holds a copy at a return, because its routine can make
///   that copy. The slots can also include other slots of the same width
///   and residue, as [`CtrFlow::run`] gives.
///
/// The flow joins the CTR of each path to a word, and continues until no
/// word changes. Each state only grows, from finite sets of constants,
/// so the flow ends.
///
/// The flow steps only the words of a [`Reach`] set. A word outside the
/// set gets no state, and its `bcctr` reaches no target.
///
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
pub(super) struct CtrFlow<'a> {
    code: &'a Code,
    reach: &'a Reach<'a>,
    writes: CtrWrites<'a>,
    /// What the paths to each word bring in CTR and in its copies, in one
    /// vector for each code segment.
    at: Vec<Vec<CtrState>>,
}

/// What each `mtctr` copies into CTR, as [`Bound::code_constants`] keeps
/// it, by segment index and address.
///
/// [`Bound::code_constants`]: super::bound::Bound::code_constants
#[derive(Clone, Copy)]
pub(super) struct CtrWrites<'a> {
    /// The constants that each `mtctr` copies.
    pub(super) constants: &'a BTreeMap<(usize, u64), Value>,
    /// Each `mtctr` that can also copy a constant that the scan dropped,
    /// so its CTR is one the scan cannot prove.
    pub(super) lost: &'a BTreeSet<(usize, u64)>,
    /// Each `mtctr` that can also copy a value of a class whose words the
    /// bound names.
    pub(super) ranged: &'a BTreeSet<(usize, u64)>,
}

impl<'a> CtrFlow<'a> {
    /// The flow before its first step. The flow steps the words that
    /// `reach` holds.
    ///
    /// Each word that [`Reach::started`] gives starts with a CTR that no
    /// word of the scan writes. Each other word starts with no path.
    pub(super) fn new(code: &'a Code, writes: CtrWrites<'a>, reach: &'a Reach<'a>) -> Self {
        let at = code
            .segments()
            .iter()
            .enumerate()
            .map(|(index, segment)| {
                (0..segment.words.len())
                    .map(|word| {
                        if reach.started(index, word) {
                            CtrState {
                                ctr: Ctr::unwritten(),
                                stack: StackRefs::started(),
                                ..CtrState::default()
                            }
                        } else {
                            CtrState::default()
                        }
                    })
                    .collect()
            })
            .collect();
        Self {
            code,
            reach,
            writes,
            at,
        }
    }

    /// Steps from each word until no word changes, and returns the number
    /// of words that it stepped.
    ///
    /// The flow joins what each return brings into one state. When that
    /// state changes, the flow joins it into the word after each link to
    /// the next word. So each return costs one join.
    ///
    /// The flow also keeps the registers and the stack slots that hold a
    /// copy at a return, as [`Returned`] gives them. When that set grows,
    /// the flow joins [`Returned::lost_copies`] of it into the word after
    /// each call.
    ///
    /// A move of r1 between the word after a call and a return brings the
    /// injected slots back at new offsets, one move at a time. So the flow
    /// keeps the slots as [`SlotSet::widened`] gives them. The set grows at
    /// most 32 times for the GPRs, once each for LR, SRR0 and HSRR0, once
    /// for each of the 11 cells, once for the mark of the FPRs and the VRs,
    /// and at most four times for each width and residue of a slot in
    /// [`SLOT_REACH`]. An `lmw` or an `stmw` near the top of the
    /// displacements can reach a word that starts past the end of
    /// [`SLOT_REACH`], and the flow steps that access as one it cannot
    /// place. The block of a `dcbz` or a vector word near the start of
    /// [`SLOT_REACH`] can put a slot past that end, and each such slot can
    /// add one more growth. The block width bounds those slots, so the set
    /// grows a finite number of times.
    ///
    /// [PPC-Book1 p:46 s:3.3.5] `lmw` and `stmw` move consecutive words from EA up, with EA = (RA|0) + EXTS(D).
    pub(super) fn run(&mut self) -> usize {
        let code = self.code;
        let real_positions = |address: u64| {
            code.real_aliases(address)
                .flat_map(move |alias| positions(code, alias))
        };
        let returns: Vec<(usize, usize)> = after_next_word_links(code)
            .flat_map(real_positions)
            .collect();
        let call_returns: Vec<(usize, usize)> =
            after_calls(code).flat_map(real_positions).collect();
        let mut returned = CtrState::default();
        let mut returned_copies = Returned::default();
        let mut injected = SlotSet::default();
        let mut work = Worklist::new(code, self.reach);
        let mut stepped = 0;
        while let Some((index, word)) = work.pop() {
            stepped += 1;
            let segment = &code.segments()[index];
            let address = segment.vaddr + (word as u64) * 4;
            let raw = segment.words[word];
            let (next, taken) = self.steps((index, word), address, raw);
            let next = next
                .into_iter()
                .flat_map(|ctr| next_words(address).map(move |to| (to, ctr.clone())));
            let taken = taken.into_iter().flat_map(|(target, ctr)| {
                direct_reach(address, target)
                    .flat_map(|to| code.real_aliases(to))
                    .map(move |alias| (alias, ctr.clone()))
            });
            for (to, ctr) in next.into_iter().chain(taken) {
                for position in positions(code, to) {
                    self.join_into(position, &ctr, &mut work);
                }
            }
            let Some(brought) = self.returned((index, word), raw) else {
                continue;
            };
            if returned_copies.grow(&brought) {
                let copies = returned_copies.lost_copies();
                for &position in &call_returns {
                    self.inject(position, &copies, &injected, &mut work);
                }
                injected = returned_copies.slots.clone();
            }
            if returned.join(&brought) {
                for &position in &returns {
                    self.join_into(position, &returned, &mut work);
                }
            }
        }
        stepped
    }

    /// Joins `copies`, the lost copies that the returns bring, into the
    /// word at `position` after a call, and queues the word when its state
    /// changes.
    ///
    /// `injected` holds the lost slots of the last injection into each
    /// word after a call. The caller keeps each slot of `injected` in
    /// `copies`. A word whose lost slots share their runs with `injected`
    /// takes the lost slots of `copies` without a set comparison.
    fn inject(
        &mut self,
        position: (usize, usize),
        copies: &CtrState,
        injected: &SlotSet,
        work: &mut Worklist,
    ) {
        let (index, word) = position;
        if !self.reach.contains(index, word) {
            return;
        }
        let state = &mut self.at[index][word];
        let changed = if state.slots.lost.shares(injected) {
            let grew = !copies.slots.lost.shares(injected);
            state.slots.lost = copies.slots.lost.clone();
            let gprs = state.copies.join(&copies.copies);
            let lr = state.lr.join(&copies.lr);
            let srrs = state.join_srrs(copies);
            let moved = !copies.moved.without(state.moved).is_empty();
            state.moved = state.moved.union(copies.moved);
            let fp_vector = copies.fp_vector && !state.fp_vector;
            state.fp_vector |= copies.fp_vector;
            gprs || lr || srrs || moved || fp_vector || grew
        } else {
            state.join(copies)
        };
        if changed {
            work.push(position);
        }
    }

    /// Joins `state` into the word at `position`, and queues the word
    /// when its state changes.
    fn join_into(&mut self, position: (usize, usize), state: &CtrState, work: &mut Worklist) {
        let (index, word) = position;
        if self.reach.contains(index, word) && self.at[index][word].join(state) {
            work.push(position);
        }
    }

    /// The state that the word `raw` at `position` brings when it returns
    /// from a routine, or `None` when the word cannot return.
    ///
    /// These words can return:
    /// - a `bclr`;
    /// - a `bcctr` that does not link, because a routine can copy LR into
    ///   CTR and branch there.
    ///
    /// The flow cannot tell which `bcctr` holds a return point in CTR, so
    /// it takes each one that does not link as a return.
    ///
    /// A `bclr` brings no copy in LR. Its target is the address in LR, and
    /// that address is the word that it returns to.
    ///
    /// [PPC-Book1 p:25 s:2.4] `bclr` branches to LR 0:61 || 0b00, and `bcctr` branches to CTR 0:61 || 0b00.
    /// [PPC-Book1 p:24 s:2.4] A `bc` with BO bit 2 at 0 decrements CTR.
    fn returned(&self, position: (usize, usize), raw: u32) -> Option<CtrState> {
        let (bo, through_lr) = match crate::decode::decode(raw) {
            Ok(PpuInstruction::Bclr { bo, .. }) => (bo, true),
            Ok(PpuInstruction::Bcctr {
                bo, link: false, ..
            }) => (bo, false),
            _ => return None,
        };
        let (index, word) = position;
        let state = &self.at[index][word];
        let ctr = if bo & PPC_BO_BIT2 == 0 {
            state.ctr.unproved()
        } else {
            state.ctr.clone()
        };
        Some(CtrState {
            ctr,
            copies: state.copies.clone(),
            slots: state.slots.clone(),
            lr: if through_lr {
                Ctr::default()
            } else {
                state.lr.clone()
            },
            srr0: state.srr0.clone(),
            hsrr0: state.hsrr0.clone(),
            moved: state.moved,
            fp_vector: state.fp_vector,
            stack: StackRefs::default(),
        })
    }

    /// The state that the word `raw` at `address` passes to the next word,
    /// and the target of a direct branch with the state that the branch
    /// passes there.
    ///
    /// `position` holds the index of the segment and of the word there. A
    /// word that does not decode passes no state, as the scan of the code
    /// constants forgets each constant there. A call passes to its target
    /// a CTR that no word of the scan writes, and no copy in a GPR, a slot
    /// or LR. It passes the copies in SRR0 and HSRR0, the cells of
    /// [`CtrState::moved`] and the mark of
    /// [`CtrState::fp_vector`]. CR, XER, the SPRs, the FPRs and the VRs keep
    /// their values across the branch.
    fn steps(
        &self,
        position: (usize, usize),
        address: u64,
        raw: u32,
    ) -> (Option<CtrState>, Option<(u64, CtrState)>) {
        let (index, word) = position;
        let state = &self.at[index][word];
        let Ok(decoded) = crate::decode::decode(raw) else {
            return (None, None);
        };
        let (next, taken) = self.ctr_steps(index, address, raw, decoded, state);
        let after = state.after(&decoded);
        let with = |ctr| CtrState {
            ctr,
            ..after.clone()
        };
        let call = calls(address, raw);
        let taken = taken.map(|(target, ctr)| {
            let state = if call {
                CtrState {
                    ctr,
                    srr0: after.srr0.clone(),
                    hsrr0: after.hsrr0.clone(),
                    moved: after.moved,
                    fp_vector: after.fp_vector,
                    stack: StackRefs::started(),
                    ..CtrState::default()
                }
            } else {
                with(ctr)
            };
            (target, state)
        });
        let next = next.map(|ctr| {
            let mut state = with(ctr);
            if call {
                state.stack.called();
            }
            state
        });
        (next, taken)
    }

    /// The CTR that the word `decoded` at `address` passes to the next
    /// word, and the target of a direct branch with the CTR that the
    /// branch passes there. The word is `raw`, in the segment at `index`,
    /// and `state` is what the paths to it bring.
    ///
    /// An `mtctr` of a GPR that holds a copy of CTR joins the copy into
    /// the constants that `writes` holds for the `mtctr`. An `mtctr` with
    /// no constant, no copy and no lost or ranged value copies a value
    /// that no word of the scan writes.
    ///
    /// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr`, forms of `mtspr`, copy RS into LR or CTR.
    fn ctr_steps(
        &self,
        index: usize,
        address: u64,
        raw: u32,
        decoded: PpuInstruction,
        state: &CtrState,
    ) -> (Option<Ctr>, Option<(u64, Ctr)>) {
        let ctr = &state.ctr;
        match decoded {
            PpuInstruction::Mtctr { rs } => {
                let written = self.writes.constants.get(&(index, address)).cloned();
                let mut ctr =
                    written.map_or_else(Ctr::default, |value| Ctr::written(address, value));
                if let Some(copy) = state.copies.get(rs) {
                    ctr.join(&copy.rewritten(address));
                }
                if self.writes.lost.contains(&(index, address)) {
                    ctr.join(&Ctr::lost());
                }
                if self.writes.ranged.contains(&(index, address)) {
                    ctr.join(&Ctr::ranged());
                }
                if ctr == Ctr::default() {
                    ctr = Ctr::unwritten();
                }
                (Some(ctr), None)
            }
            PpuInstruction::B { offset, aa, link } => {
                let target = branch_target(address, i64::from(offset), aa);
                let next = branched(address, raw, 0b10100, link, ctr);
                (next, Some((target, taken(address, raw, 0b10100, ctr))))
            }
            PpuInstruction::Bc {
                bo,
                offset,
                aa,
                link,
                ..
            } => {
                let target = branch_target(address, i64::from(offset), aa);
                let next = branched(address, raw, bo, link, ctr);
                (next, Some((target, taken(address, raw, bo, ctr))))
            }
            PpuInstruction::Bclr { bo, link, .. } | PpuInstruction::Bcctr { bo, link, .. } => {
                (branched(address, raw, bo, link, ctr), None)
            }
            PpuInstruction::Sc { lev: 1 } => (Some(after_hypercall(ctr)), None),
            _ if never_falls_through(&decoded) => (None, None),
            _ => (Some(ctr.clone()), None),
        }
    }

    /// Adds the target of each `bcctr` to `targets`, by the word that
    /// wrote each constant that the paths to it bring in CTR, and returns
    /// the [`IndirectBound::lost_targets`].
    ///
    /// [`IndirectBound::lost_targets`]: super::IndirectBound::lost_targets
    ///
    /// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00, and `bcctr` reaches CTR0:61 || 0b00.
    pub(super) fn bcctr_targets(
        &self,
        targets: &mut BTreeMap<u64, BTreeSet<u64>>,
    ) -> BTreeSet<u64> {
        self.register_targets(
            targets,
            |decoded| matches!(decoded, PpuInstruction::Bcctr { .. }),
            |state| &state.ctr,
        )
    }

    /// Adds the target of each `bclr` that the copy of CTR in LR gives to
    /// `targets`, by the word that wrote each constant, and returns the
    /// address of each `bclr` whose copy the scan cannot prove.
    ///
    /// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00, and `bcctr` reaches CTR0:61 || 0b00.
    pub(super) fn bclr_targets(&self, targets: &mut BTreeMap<u64, BTreeSet<u64>>) -> BTreeSet<u64> {
        self.register_targets(
            targets,
            |decoded| matches!(decoded, PpuInstruction::Bclr { .. }),
            |state| &state.lr,
        )
    }

    /// The address of each `rfid` whose SRR0 can hold a copy of CTR, and
    /// of each `hrfid` whose HSRR0 can hold one.
    ///
    /// The flow does not model the translation that SRR1 or HSRR1 gives
    /// the target. So a copy of a constant that the scan knows also makes
    /// the word a lost target.
    ///
    /// [PPC-Book3 p:13 s:2.3] `rfid` fetches the next instruction from SRR0 under the MSR that SRR1 gives.
    pub(super) fn srr_lost_targets(&self) -> BTreeSet<u64> {
        let mut lost = BTreeSet::new();
        for (index, (segment, states)) in self.code.segments().iter().zip(&self.at).enumerate() {
            for (word, ((address, raw), state)) in segment.addressed().zip(states).enumerate() {
                let copy = match (raw >> 26, (raw >> 1) & 0x3FF) {
                    (19, 18) => &state.srr0,
                    (19, 274) => &state.hsrr0,
                    _ => continue,
                };
                if self.reach.contains(index, word) && copy.unproved().lost {
                    lost.insert(address);
                }
            }
        }
        lost
    }

    /// The address of each `bcctr` that the paths reach only with CTR
    /// constants.
    ///
    /// Such a `bcctr` reaches only the targets that
    /// [`Self::bcctr_targets`] gives. These are not in the set:
    /// - a `bcctr` that no path reaches;
    /// - the invalid form with BO bit 2 at 0, which the scan takes to
    ///   decrement CTR;
    /// - a `bcctr` that a constant of a writer in `open_writers` reaches.
    ///
    /// `open_writers` holds the address of each word that writes CTR from
    /// a GPR that can also hold a value with no constant and no mark.
    ///
    /// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
    pub(super) fn closed_bcctrs(&self, open_writers: &BTreeSet<u64>) -> BTreeSet<u64> {
        let mut closed = BTreeSet::new();
        for (index, (segment, states)) in self.code.segments().iter().zip(&self.at).enumerate() {
            for (word, ((address, raw), state)) in segment.addressed().zip(states).enumerate() {
                let bcctr = matches!(
                    crate::decode::decode(raw),
                    Ok(PpuInstruction::Bcctr { bo, .. }) if bo & PPC_BO_BIT2 != 0
                );
                let ctr = &state.ctr;
                let only_known = !ctr.known.is_empty()
                    && !ctr.lost
                    && !ctr.ranged
                    && !ctr.unwritten
                    && ctr.known.keys().all(|by| !open_writers.contains(by));
                if bcctr && only_known && self.reach.contains(index, word) {
                    closed.insert(address);
                }
            }
        }
        closed
    }

    /// Whether a path reaches a `bcctr` that does not link with a CTR that
    /// the scan does not know.
    ///
    /// The paths bring such a CTR in these cases:
    /// - no word of the scan writes CTR;
    /// - a writer in `open_writers` writes CTR.
    ///
    /// The `bcctr` can go to code that no segment holds, such as code
    /// that the kernel loads at run time. That code can write r2 and
    /// return through LR to the return point of an earlier call.
    ///
    /// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
    pub(super) fn open_tail_branch(&self, open_writers: &BTreeSet<u64>) -> bool {
        self.code
            .segments()
            .iter()
            .zip(&self.at)
            .enumerate()
            .any(|(index, (segment, states))| {
                segment
                    .addressed()
                    .zip(states)
                    .enumerate()
                    .any(|(word, ((_, raw), state))| {
                        let tail = matches!(
                            crate::decode::decode(raw),
                            Ok(PpuInstruction::Bcctr { link: false, .. })
                        );
                        let ctr = &state.ctr;
                        let open =
                            ctr.unwritten || ctr.known.keys().any(|by| open_writers.contains(by));
                        tail && open && self.reach.contains(index, word)
                    })
            })
    }

    /// Adds to `targets` the constants that `register` gives at each
    /// branch for which `branch` holds, by the word that wrote each one,
    /// and returns the address of each such branch whose value the scan
    /// cannot prove.
    fn register_targets(
        &self,
        targets: &mut BTreeMap<u64, BTreeSet<u64>>,
        branch: fn(&PpuInstruction) -> bool,
        register: fn(&CtrState) -> &Ctr,
    ) -> BTreeSet<u64> {
        let mut lost = BTreeSet::new();
        for (index, (segment, states)) in self.code.segments().iter().zip(&self.at).enumerate() {
            for (word, ((address, raw), state)) in segment.addressed().zip(states).enumerate() {
                if !self.reach.contains(index, word)
                    || !crate::decode::decode(raw).is_ok_and(|decoded| branch(&decoded))
                {
                    continue;
                }
                let ctr = register(state);
                for (&by, value) in &ctr.known {
                    targets
                        .entry(by)
                        .or_default()
                        .extend(value.constants().iter().map(|&ctr| ctr & !0b11));
                }
                if ctr.lost {
                    lost.insert(address);
                }
            }
        }
        lost
    }
}

/// The CTR that an `sc` with LEV = 1 passes to the next word, when `ctr`
/// is what the paths to the `sc` bring.
///
/// lv1 runs before control returns to the next word. Its return from a
/// hypercall in its table puts the handler in CTR, and its return past
/// the table keeps CTR. So the next word gets `ctr` and also a value
/// that the scan cannot prove.
///
/// [PPC-Book1 p:26 s:2.4.2] The special registers that `sc` alters depend on the system service.
/// [OFW-4.93 lv1 a:0x0F80] `mtctr r1` puts the table entry in CTR before the handler runs.
fn after_hypercall(ctr: &Ctr) -> Ctr {
    let mut after = ctr.clone();
    after.join(&Ctr::lost());
    after
}

/// The CTR that a direct branch at `address` passes to its target. The
/// branch is the word `raw`, with the BO field `bo`, and `ctr` is what
/// the paths to the branch bring.
///
/// A decrement leaves CTR at a value that the scan cannot prove, because
/// a loop can run it more than once. The flow does not follow CTR into
/// the routine that a call runs. The bound takes the routine to start
/// with a CTR that no word of the scan writes, as at an indirect entry.
///
/// [PPC-Book1 p:24 s:2.4] A `bc` with BO bit 2 at 0 decrements CTR.
fn taken(address: u64, raw: u32, bo: u8, ctr: &Ctr) -> Ctr {
    if calls(address, raw) {
        return Ctr::unwritten();
    }
    if bo & PPC_BO_BIT2 == 0 {
        ctr.unproved()
    } else {
        ctr.clone()
    }
}

/// The CTR that a branch at `address` passes to the next word, or `None`
/// when it cannot fall through. The branch is the word `raw`, with the
/// BO field `bo`, and it writes LR when `link` is set. `ctr` is what the
/// paths to the branch bring.
///
/// A `bc` with BO 1a00t that does not link falls through only when the
/// decremented CTR is 0. A `bcctr` then reaches address 0 in either
/// mode, and the `bc` is the word that wrote CTR. The taken path brings
/// its own CTR to the target.
///
/// Each other decrement leaves CTR at a value that the scan cannot prove.
/// A call leaves CTR at any value, because its routine can write CTR
/// before it returns.
///
/// [PPC-Book1 p:24 s:2.4] A `bc` with BO bit 2 at 0 decrements CTR.
/// [PPC-Book1 p:20 s:2.4.1] BO 1a00t decrements CTR, then branches if CTR M:63 is not 0, with M = 0 in 64-bit mode and M = 32 in 32-bit mode.
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
fn branched(address: u64, raw: u32, bo: u8, link: bool, ctr: &Ctr) -> Option<Ctr> {
    if !falls_through(bo, link) {
        return None;
    }
    Some(if calls(address, raw) {
        Ctr::lost()
    } else if bo & PPC_BO_BIT2 != 0 {
        ctr.clone()
    } else if bo & 0b10110 == 0b10000 && !link {
        Ctr::written(address, Value::One(0))
    } else {
        ctr.unproved()
    })
}

/// The words that [`CtrFlow::run`] has yet to step from, by the index of
/// the segment and of the word there.
struct Worklist {
    /// Whether each word is in `pending`, in one vector for each segment.
    queued: Vec<Vec<bool>>,
    pending: Vec<(usize, usize)>,
}

impl Worklist {
    /// A worklist that holds each word of `code` that `reach` holds, with
    /// the first word next.
    fn new(code: &Code, reach: &Reach<'_>) -> Self {
        let queued: Vec<Vec<bool>> = code
            .segments()
            .iter()
            .enumerate()
            .map(|(index, segment)| {
                (0..segment.words.len())
                    .map(|word| reach.contains(index, word))
                    .collect()
            })
            .collect();
        let pending = queued
            .iter()
            .enumerate()
            .flat_map(|(index, words)| {
                words
                    .iter()
                    .enumerate()
                    .filter(|&(_, &queued)| queued)
                    .map(move |(word, _)| (index, word))
            })
            .rev()
            .collect();
        Self { queued, pending }
    }

    /// Takes the next word.
    fn pop(&mut self) -> Option<(usize, usize)> {
        let (index, word) = self.pending.pop()?;
        self.queued[index][word] = false;
        Some((index, word))
    }

    /// Queues the word at `position`, unless it is in the list.
    fn push(&mut self, position: (usize, usize)) {
        let (index, word) = position;
        if !self.queued[index][word] {
            self.queued[index][word] = true;
            self.pending.push(position);
        }
    }
}

/// The index of the segment and of the word of each segment that holds a
/// word at `address`.
pub(super) fn positions(code: &Code, address: u64) -> impl Iterator<Item = (usize, usize)> + '_ {
    code.segments()
        .iter()
        .enumerate()
        .filter_map(move |(index, segment)| {
            let offset = address.checked_sub(segment.vaddr)?;
            if offset % 4 != 0 {
                return None;
            }
            let word = usize::try_from(offset / 4).ok()?;
            (word < segment.words.len()).then_some((index, word))
        })
}

#[cfg(test)]
#[path = "../tests/indirect_entry_ctr_flow_bound_tests.rs"]
mod bound_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_ctr_flow_inject_tests.rs"]
mod inject_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_ctr_flow_srr_inject_tests.rs"]
mod srr_inject_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_ctr_flow_ranged_tests.rs"]
mod ranged_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_ctr_flow_widen_tests.rs"]
mod widen_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_ctr_flow_unwritten_tests.rs"]
mod unwritten_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry_ctr_flow_hypercall_console_tests.rs"]
mod hypercall_console_tests;
