//! The GPRs and the stack doublewords that can hold an address in the
//! stack, as an offset from r1, for the CTR flow.
//!
//! A load or a store through a GPR that holds r1 plus a constant reaches
//! the stack slot at that constant plus its displacement. A load of r1
//! from a doubleword that holds r1 plus a constant, such as the back
//! chain that `stdu r1,-N(r1)` stores, moves r1 by that constant.
//!
//! [PPC-Book1 p:15 s:1.12.2] An effective address is the sum of an address and a signed offset, so two bases that hold the same address reach the same doubleword.
//! [PPC-Book1 p:40 s:3.3.3] A store with update places EA into RA.

use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

use super::constants::{computed_from, gpr_bit, GprStep, Step};
use super::stack_access::SLOT_REACH;
use crate::caller_census::{surely_written_gprs, written_gprs};
use crate::instruction::PpuInstruction;

/// The addresses in the stack that a GPR or a stack doubleword can hold.
///
/// The value with no field set holds no address in the stack that the
/// flow follows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct StackRef {
    /// The one offset from r1 of an address that it can hold.
    pub(super) offset: Option<i64>,
    /// Whether it can hold an address in the stack at an offset that the
    /// flow cannot place.
    pub(super) unplaced: bool,
    /// Whether it can also hold a value that is no address that the flow
    /// places.
    pub(super) other: bool,
}

impl StackRef {
    /// The address at `offset` from r1.
    ///
    /// An offset out of [`SLOT_REACH`] gives an address that the flow
    /// cannot place.
    pub(super) fn at(offset: i64) -> Self {
        if SLOT_REACH.contains(&offset) {
            Self {
                offset: Some(offset),
                ..Self::default()
            }
        } else {
            Self::unplaced()
        }
    }

    /// An address in the stack that the flow cannot place.
    fn unplaced() -> Self {
        Self {
            unplaced: true,
            ..Self::default()
        }
    }

    /// Whether it can hold an address in the stack.
    pub(super) fn in_stack(self) -> bool {
        self.offset.is_some() || self.unplaced
    }

    /// The offset of the one address that it surely holds.
    pub(super) fn exact(self) -> Option<i64> {
        self.offset.filter(|_| !self.other && !self.unplaced)
    }

    /// The value after `by` is added to it.
    ///
    /// A sum out of [`SLOT_REACH`] is an address that the flow cannot
    /// place.
    pub(super) fn added(self, by: i64) -> Self {
        match self.offset {
            Some(offset) => match offset
                .checked_add(by)
                .filter(|sum| SLOT_REACH.contains(sum))
            {
                Some(sum) => Self {
                    offset: Some(sum),
                    ..self
                },
                None => Self {
                    offset: None,
                    unplaced: true,
                    ..self
                },
            },
            None => self,
        }
    }

    /// The value that can also be a value that is no address that the
    /// flow places.
    fn or_other(self) -> Self {
        Self {
            other: true,
            ..self
        }
    }

    /// The value that a path brings either `self` or `other`.
    fn join(self, other: Self) -> Self {
        let (offset, apart) = match (self.offset, other.offset) {
            (Some(one), Some(two)) => (Some(one), one != two),
            (one, two) => (one.or(two), false),
        };
        let unplaced = self.unplaced || other.unplaced || apart;
        Self {
            offset: offset.filter(|_| !unplaced),
            unplaced,
            other: self.other || other.other,
        }
    }
}

/// Where a load or a store reaches the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// At `by` plus the offset of each slot of the access from its base.
    ///
    /// When `surely` is not set, the access can also reach memory that is
    /// not in the stack.
    At { by: i64, surely: bool },
    /// At an offset that the flow cannot place.
    Unplaced,
}

/// What the paths to one word bring in the GPRs and in the stack
/// doublewords that can hold an address in the stack.
///
/// The state of a word that no path reaches holds nothing. In a state that
/// a path reaches, a GPR or a doubleword with no entry holds no address
/// that the flow follows. r1 holds the address at 0, and has no entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct StackRefs {
    /// Whether a path reaches the word.
    reached: bool,
    /// The GPRs other than r1 that can hold an address in the stack.
    gprs: BTreeMap<u8, StackRef>,
    /// The doublewords that can hold an address in the stack, by their
    /// offset from r1.
    slots: BTreeMap<i64, StackRef>,
    /// Whether a doubleword at an offset that the flow cannot place can
    /// hold an address in the stack.
    ///
    /// While it is set, `slots` holds no entry.
    unplaced_slot: bool,
}

/// The most doublewords that a state keeps by their offset.
///
/// A state with more of them keeps [`StackRefs::unplaced_slot`] in their
/// place, so a loop that moves r1 keeps a finite state.
const SLOT_LIMIT: usize = 64;

impl StackRefs {
    /// The state at the start of a path, with no address in a GPR other
    /// than r1 or in a doubleword.
    pub(super) fn started() -> Self {
        Self {
            reached: true,
            ..Self::default()
        }
    }

    /// What `gpr` can hold.
    pub(super) fn gpr(&self, gpr: u8) -> StackRef {
        if gpr == 1 {
            StackRef::at(0)
        } else {
            self.gprs.get(&gpr).copied().unwrap_or_default()
        }
    }

    /// Where the word reaches the stack when it forms its EA from `ra`, or
    /// from `ra` and `rb` for an indexed form, or `None` when it reaches
    /// no address in the stack that the flow follows.
    ///
    /// RA = 0 stands for the value 0.
    ///
    /// [PPC-Book1 p:33 s:3.3.2] A load computes EA as (RA|0) + D, or as (RA|0) + (RB) for an indexed form.
    pub(super) fn place(&self, ra: u8, rb: Option<u8>) -> Option<Place> {
        let (base, index) = match (ra, rb) {
            (0, None) => return None,
            (0, Some(rb)) => (rb, None),
            (ra, rb) => (ra, rb),
        };
        let base = self.gpr(base);
        match index.map(|index| self.gpr(index)) {
            Some(index) if base.in_stack() || index.in_stack() => Some(Place::Unplaced),
            Some(_) => None,
            None if base.unplaced => Some(Place::Unplaced),
            None => base.offset.map(|by| Place::At {
                by,
                surely: !base.other,
            }),
        }
    }

    /// Whether a doubleword can hold an address in the stack.
    fn slots_hold(&self) -> bool {
        self.unplaced_slot || !self.slots.is_empty()
    }

    /// What a load of the eight bytes at `place` plus `offset` gets.
    pub(super) fn loaded(&self, place: Place, offset: i64) -> StackRef {
        let unplaced = if self.unplaced_slot {
            StackRef::unplaced().or_other()
        } else {
            StackRef::default()
        };
        match place {
            Place::At { by, surely } => {
                let Some(at) = by.checked_add(offset) else {
                    return self.loaded(Place::Unplaced, 0);
                };
                let held = self.slots.get(&at).copied().unwrap_or_default();
                let held = if surely { held } else { held.or_other() };
                held.join(unplaced)
            }
            Place::Unplaced if self.slots_hold() => StackRef::unplaced().or_other(),
            Place::Unplaced => StackRef::default(),
        }
    }

    /// Writes `width` bytes at `place` plus `offset` with `stored`.
    ///
    /// Only a store of eight bytes keeps an address. A store that surely
    /// writes a doubleword removes what it held. Any other store can
    /// leave what the doubleword held.
    pub(super) fn store(&mut self, place: Place, offset: i64, width: u8, stored: StackRef) {
        let stored = if width == 8 {
            stored
        } else {
            StackRef::default()
        };
        let Place::At { by, surely } = place else {
            for held in self.slots.values_mut() {
                *held = held.or_other();
            }
            if stored.in_stack() {
                self.unplace_slots();
            }
            return;
        };
        let Some(offset) = by.checked_add(offset) else {
            self.store(Place::Unplaced, 0, width, stored);
            return;
        };
        let end = offset + i64::from(width);
        let written: Vec<i64> = self
            .slots
            .range(offset - 7..end)
            .map(|(&held, _)| held)
            .collect();
        for held in written {
            if surely {
                self.slots.remove(&held);
            } else if let Some(value) = self.slots.get_mut(&held) {
                *value = value.or_other();
            }
        }
        if !stored.in_stack() || self.unplaced_slot {
            return;
        }
        if !SLOT_REACH.contains(&offset) {
            self.unplace_slots();
            return;
        }
        let value = if surely { stored } else { stored.or_other() };
        let value = match self.slots.get(&offset) {
            Some(&held) if !surely => held.join(value),
            _ => value,
        };
        self.slots.insert(offset, value);
        if self.slots.len() > SLOT_LIMIT {
            self.unplace_slots();
        }
    }

    fn unplace_slots(&mut self) {
        self.slots.clear();
        self.unplaced_slot = true;
    }

    /// The state after the word `decoded` writes its GPRs.
    ///
    /// `loaded` holds the value that a load of eight bytes gives its
    /// GPR, and `update` holds the value that an update form gives RA.
    /// A GPR that a word steps from a GPR that holds an address gets that
    /// address plus the step. Another word that computes a GPR from such
    /// a GPR gives an address that the flow cannot place. Each other GPR
    /// that the word surely writes holds no address. A GPR that the word
    /// can write keeps what it held and can also hold another value.
    ///
    /// The state keeps r1 at 0. The caller moves the state when the word
    /// writes r1.
    ///
    /// [PPC-Book1 p:51 s:3.3.8] `addi` and `addis` add EXTS(SI) or EXTS(SI || 0x0000) to RA, or to 0 when RA is 0.
    /// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
    pub(super) fn written(
        &mut self,
        decoded: &PpuInstruction,
        loaded: Option<(u8, StackRef)>,
        update: Option<(u8, StackRef)>,
    ) {
        let computed = match GprStep::of(*decoded) {
            Some(GprStep {
                rt,
                source: Some(source),
                step,
            }) => {
                let from = self.gpr(source);
                let value = match step {
                    Step::Add(by) => from.added(by),
                    step if step.keeps_value() => from,
                    _ if from.in_stack() => StackRef::unplaced().or_other(),
                    _ => StackRef::default(),
                };
                Some((rt, value))
            }
            _ => match *decoded {
                PpuInstruction::Mr { ra, rs } => Some((ra, self.gpr(rs))),
                _ => computed_from(decoded).map(|(rt, sources)| {
                    let in_stack = (0..32)
                        .filter(|&gpr| sources & gpr_bit(gpr) != 0)
                        .any(|gpr| self.gpr(gpr).in_stack());
                    let value = if in_stack {
                        StackRef::unplaced().or_other()
                    } else {
                        StackRef::default()
                    };
                    (rt, value)
                }),
            },
        };
        let surely = surely_written_gprs(decoded);
        let maybe = written_gprs(decoded) & !surely;
        self.gprs.retain(|&gpr, _| surely & gpr_bit(gpr) == 0);
        for (gpr, held) in &mut self.gprs {
            if maybe & gpr_bit(*gpr) != 0 {
                *held = held.or_other();
            }
        }
        for (gpr, value) in [computed, update, loaded].into_iter().flatten() {
            self.set(gpr, value);
        }
    }

    fn set(&mut self, gpr: u8, value: StackRef) {
        if gpr == 1 {
            return;
        }
        if value.in_stack() {
            self.gprs.insert(gpr, value);
        } else {
            self.gprs.remove(&gpr);
        }
    }

    /// The state after a call returns, as the word after the call gets it.
    ///
    /// The routine can write each GPR. The flow takes it to keep r1 and the
    /// doublewords of the stack, as it does for the stack slots that hold a
    /// copy of CTR.
    pub(super) fn called(&mut self) {
        for held in self.gprs.values_mut() {
            *held = held.or_other();
        }
    }

    /// The state after r1 moves by `by`.
    pub(super) fn moved(&mut self, by: i64) {
        let Some(back) = by.checked_neg() else {
            self.unprovable();
            return;
        };
        for held in self.gprs.values_mut() {
            *held = held.added(back);
        }
        let slots = std::mem::take(&mut self.slots);
        for (offset, held) in slots {
            match offset
                .checked_add(back)
                .filter(|offset| SLOT_REACH.contains(offset))
            {
                Some(offset) => {
                    self.slots.insert(offset, held.added(back));
                }
                None => {
                    self.unplace_slots();
                    return;
                }
            }
        }
    }

    /// The state after a word writes r1 with a value that the flow cannot
    /// place.
    pub(super) fn unprovable(&mut self) {
        for held in self.gprs.values_mut() {
            if held.offset.is_some() {
                *held = StackRef {
                    offset: None,
                    unplaced: true,
                    other: held.other,
                };
            }
        }
        if self.slots_hold() {
            self.unplace_slots();
        }
    }

    /// Joins `other` into `self`, and returns whether `self` changed.
    ///
    /// A GPR or a doubleword that only one of two reached states holds an
    /// address in can also hold another value.
    pub(super) fn join(&mut self, other: &Self) -> bool {
        if !other.reached {
            return false;
        }
        if !self.reached {
            *self = other.clone();
            return true;
        }
        let mut changed = join_map(&mut self.gprs, &other.gprs);
        if other.unplaced_slot {
            changed |= !self.unplaced_slot;
            self.unplace_slots();
        } else if !self.unplaced_slot {
            changed |= join_map(&mut self.slots, &other.slots);
            if self.slots.len() > SLOT_LIMIT {
                self.unplace_slots();
            }
        }
        changed
    }
}

/// Joins `other` into `own`, where a key that one map lacks holds no
/// address, and returns whether `own` changed.
fn join_map<K: Ord + Copy>(own: &mut BTreeMap<K, StackRef>, other: &BTreeMap<K, StackRef>) -> bool {
    let mut changed = false;
    for (key, held) in own.iter_mut() {
        let joined = match other.get(key) {
            Some(&value) => held.join(value),
            None => held.or_other(),
        };
        changed |= joined != *held;
        *held = joined;
    }
    for (&key, &value) in other {
        if let Entry::Vacant(entry) = own.entry(key) {
            entry.insert(value.or_other());
            changed = true;
        }
    }
    changed
}
