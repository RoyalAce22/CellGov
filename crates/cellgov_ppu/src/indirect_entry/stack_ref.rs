//! The GPRs and the stack doublewords that can hold an address in the
//! stack, as an offset from r1, for the CTR flow and the LR copies.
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
use super::fp_vector::{vector_access, Access, VECTOR_SPAN};
use super::stack_access::{r1_move, Indexed, Load, StackAccess, SLOT_REACH};
use cellgov_ps3_abi::hw::ppu::VOLATILE_GPR_MASK;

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

    /// The value that results when it adds `by` to its offset.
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
    /// When `surely` is not set, the access need not reach those slots.
    At { by: i64, surely: bool },
    /// At an offset that the flow cannot place.
    Unplaced,
}

/// A load or a store of one register per slot that reaches the stack, as
/// [`StackRefs::placed`] gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Placed {
    /// Where the access reaches the stack.
    pub(super) place: Place,
    /// The access, with the slot of each part at its offset from the base.
    pub(super) access: StackAccess,
    /// Whether the word reverses the order of the bytes that it moves.
    pub(super) reversed: bool,
    /// The RA that an update form with a displacement writes, with the
    /// address that it gets.
    update: Option<(u8, StackRef)>,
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
    /// Whether a word of [`can_write_r1`] ran, so an address from before
    /// the word can lie at another offset from r1 than the state gives.
    ///
    /// While it is set, two addresses at one offset can be two different
    /// doublewords. No store then removes an address that the state holds
    /// in a doubleword.
    r1_apart: bool,
}

/// Whether `decoded` can write r1 and can also leave r1 unchanged, as
/// [`written_gprs`] and [`surely_written_gprs`] give it.
///
/// An `sc` does not count. The flow takes its handler to keep r1, as
/// [`StackRefs::called`] takes a routine to keep it.
pub(super) fn can_write_r1(decoded: &PpuInstruction) -> bool {
    !matches!(decoded, PpuInstruction::Sc { .. })
        && written_gprs(decoded) & !surely_written_gprs(decoded) & gpr_bit(1) != 0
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

    /// The stack place that the word reaches with an EA from `ra`.
    ///
    /// An indexed form passes `rb` too. Returns `None` when the word
    /// reaches no address in the stack that the flow follows.
    ///
    /// RA = 0 stands for the value 0.
    ///
    /// [PPC-Book1 p:34 s:3.3.2] A load computes EA as (RA|0) + D, or as (RA|0) + (RB) for an indexed form.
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

    /// The load or the store of one register per slot that `decoded`
    /// makes in the stack, or `None` when it reaches no address in the
    /// stack that the flow follows.
    ///
    /// No store surely reaches its slot after a word of [`can_write_r1`],
    /// until [`Self::unprovable`] unplaces the addresses from before it.
    pub(super) fn placed(&self, decoded: &PpuInstruction) -> Option<Placed> {
        let mut placed = self.placed_at(decoded)?;
        if let Place::At { surely, .. } = &mut placed.place {
            *surely &= !self.r1_apart || placed.access.load != Load::None;
        }
        Some(placed)
    }

    /// The access that [`Self::placed`] gives, before a set
    /// [`Self::r1_apart`] clears the `surely` of a store.
    ///
    /// An `stq` can leave storage as it was, because the PPE does not
    /// implement it and its error handler need not emulate it.
    ///
    /// [PPC-Book2 p:25 s:3.3] `stwcx.` and `stdcx.` store only while a reservation holds, and otherwise leave storage as it was.
    /// [CBE-Handbook p:738 s:A.2.3.2] The optional Book III words that the PPE implements are `tlbie`, `tlbiel`, `tlbsync` and `mtmsr`.
    fn placed_at(&self, decoded: &PpuInstruction) -> Option<Placed> {
        if let Some((ra, access)) = StackAccess::displaced(decoded) {
            let place = match (decoded, self.place(ra, None)?) {
                (PpuInstruction::PpePrivileged { .. }, Place::At { by, .. }) => {
                    Place::At { by, surely: false }
                }
                (_, place) => place,
            };
            let update = access
                .moves_r1
                .filter(|_| ra != 1)
                .map(|by| (ra, self.gpr(ra).added(by)));
            return Some(Placed {
                place,
                access,
                reversed: false,
                update,
            });
        }
        let indexed = Indexed::of(decoded)?;
        let place = match (decoded, self.place(indexed.ra, Some(indexed.rb))?) {
            (PpuInstruction::Stwcx { .. } | PpuInstruction::Stdcx { .. }, Place::At { by, .. }) => {
                Place::At { by, surely: false }
            }
            (_, place) => place,
        };
        Some(Placed {
            place,
            access: indexed.access,
            reversed: indexed.reversed,
            update: None,
        })
    }

    /// Steps the state through the word `decoded`, and returns the
    /// constant that the word adds to r1 when it writes r1 with an address
    /// that the flow places.
    ///
    /// After a word that surely writes r1, the state moves by that
    /// constant, or takes r1 to hold an address that it cannot place.
    ///
    /// After a word of [`can_write_r1`], the state keeps each offset and
    /// sets [`Self::r1_apart`]. A caller that must not place an address
    /// from before the word then calls [`Self::unprovable`].
    pub(super) fn step(&mut self, decoded: &PpuInstruction) -> Option<i64> {
        let (loaded, update) = match self.placed_at(decoded) {
            Some(placed) => (self.access_step(&placed), placed.update),
            None => {
                self.block_step(decoded);
                (Vec::new(), None)
            }
        };
        let r1 = self.r1_after(decoded, &loaded);
        self.written(decoded, &loaded, update);
        if surely_written_gprs(decoded) & gpr_bit(1) != 0 {
            match r1 {
                Some(by) => self.moved(by),
                None => self.unprovable(),
            }
        } else if can_write_r1(decoded) {
            self.r1_apart = true;
        }
        r1
    }

    /// Steps the doublewords through the access `placed`, and returns what
    /// each load of eight bytes gives its GPR.
    ///
    /// An `lq` makes two such loads, one into RT and one into RT+1. A store
    /// of all eight bytes of a GPR keeps the address that the GPR holds.
    /// Each other store keeps none.
    ///
    /// [PPC-Book3 p:92 s:8.4] `lq` loads the doubleword at EA into RT and the one at EA+8 into RT+1.
    fn access_step(&mut self, placed: &Placed) -> Vec<(u8, StackRef)> {
        let mut loaded = Vec::new();
        for part in &placed.access.parts {
            let (offset, width) = part.slot;
            let whole = width == 8 && part.shift == 0 && !placed.reversed;
            match (part.gpr, placed.access.load) {
                (gpr, Load::None) => {
                    let stored = gpr
                        .filter(|_| whole)
                        .map(|gpr| self.gpr(gpr))
                        .unwrap_or_default();
                    self.store(placed.place, offset, width, stored);
                }
                (Some(gpr), _) if whole => loaded.push((gpr, self.loaded(placed.place, offset))),
                _ => {}
            }
        }
        loaded
    }

    /// Steps the doublewords through a store that can reach any byte of a
    /// block, which writes no address in the stack.
    ///
    /// These words make such a store:
    /// - a `dcbz`;
    /// - a vector store, as [`VECTOR_SPAN`] gives its bytes;
    /// - an `stswx`, whose bytes the flow cannot place.
    ///
    /// [PPC-Book2 p:20 s:3.2] `dcbz` sets each byte of the block that holds the byte at EA to 0.
    /// [CBE-Handbook p:147 s:6.1.6.4] The CBE line that `dcbz` clears is 128 bytes, so its block runs from 127 bytes before EA to 127 bytes after it.
    /// [PPC-Book1 p:49 s:3.3.6] `stswx` stores the number of bytes that XER 57:63 gives, at EA = (RA|0) + (RB).
    fn block_step(&mut self, decoded: &PpuInstruction) {
        let (block, ra, rb) = match *decoded {
            PpuInstruction::Dcbz { ra, rb } => (Some((-127, 255)), ra, rb),
            PpuInstruction::Stswx { ra, rb, .. } => (None, ra, rb),
            _ => match vector_access(decoded) {
                Some((Access::Store, ra, rb)) => (Some(VECTOR_SPAN), ra, rb),
                _ => return,
            },
        };
        let Some(place) = self.place(ra, Some(rb)) else {
            return;
        };
        match (place, block) {
            (Place::At { by, .. }, Some((offset, width))) => {
                let place = Place::At {
                    by: offset + by,
                    surely: false,
                };
                self.store(place, 0, width, StackRef::default());
            }
            _ => self.store(Place::Unplaced, 0, 1, StackRef::default()),
        }
    }

    /// The constant that the word `decoded` adds to r1, when it writes r1
    /// with an address that the flow places.
    ///
    /// `loaded` holds what each load of eight bytes gives its GPR. These
    /// words write such an address:
    /// - a word that moves r1 by a constant, as [`r1_move`] gives;
    /// - a step of a GPR that holds r1 plus a constant, such as
    ///   `mr r1,r31` or `addi r1,r31,N`;
    /// - a load of a doubleword that holds r1 plus a constant, such as
    ///   the back chain `ld r1,0(r1)`.
    ///
    /// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
    fn r1_after(&self, decoded: &PpuInstruction, loaded: &[(u8, StackRef)]) -> Option<i64> {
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
                Step::Add(by) => self.gpr(source).added(by),
                step if step.keeps_value() => self.gpr(source),
                _ => return None,
            },
            (_, PpuInstruction::Mr { ra: 1, rs }) => self.gpr(rs),
            _ => loaded.iter().find(|&&(gpr, _)| gpr == 1)?.1,
        };
        value.exact()
    }

    /// Whether a doubleword can hold an address in the stack.
    fn slots_hold(&self) -> bool {
        self.unplaced_slot || !self.slots.is_empty()
    }

    /// What a load of the eight bytes at `place` plus `offset` gets.
    fn loaded(&self, place: Place, offset: i64) -> StackRef {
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
    /// writes a doubleword removes what it held, unless
    /// [`Self::r1_apart`] is set. Any other store can leave what the
    /// doubleword held.
    ///
    /// While [`Self::r1_apart`] is set, a store of an address that surely
    /// reaches `place` gives the doubleword at its offset:
    /// - the stored address alone, when the doubleword held no address;
    /// - otherwise, the join of the held address and the stored one.
    fn store(&mut self, place: Place, offset: i64, width: u8, stored: StackRef) {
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
        let removes = surely && !self.r1_apart;
        let joins = surely && stored.in_stack();
        let end = offset + i64::from(width);
        let written: Vec<i64> = self
            .slots
            .range(offset - 7..end)
            .map(|(&held, _)| held)
            .collect();
        for held in written {
            if removes {
                self.slots.remove(&held);
            } else if joins && held == offset {
                // The join below adds the stored address to this value.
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
            Some(&held) => held.join(value),
            None => value,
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
    /// `loaded` holds the value that each load of eight bytes gives its
    /// GPR, and `update` holds the value that an update form gives RA.
    /// A GPR that the word surely writes, and that `loaded` and `update`
    /// do not name, holds:
    /// - after a step from a GPR that holds an address: that address plus
    ///   the step;
    /// - after another computation from such a GPR: an address that the
    ///   flow cannot place;
    /// - otherwise: no address.
    ///
    /// A GPR that the word can write, but does not surely write, can hold
    /// what it held, the value that the word gives it, or another value.
    ///
    /// The state keeps r1 at 0. The caller moves the state when the word
    /// writes r1.
    ///
    /// [PPC-Book1 p:51 s:3.3.8] `addi` and `addis` add EXTS(SI) or EXTS(SI || 0x0000) to RA, or to 0 when RA is 0.
    /// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
    fn written(
        &mut self,
        decoded: &PpuInstruction,
        loaded: &[(u8, StackRef)],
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
        let writes = [computed, update].into_iter().flatten();
        for (gpr, value) in writes.chain(loaded.iter().copied()) {
            let value = if surely & gpr_bit(gpr) != 0 {
                value
            } else {
                self.gpr(gpr).join(value).or_other()
            };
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
    /// The flow takes the routine to keep r1, the stack doublewords, and
    /// the address in each GPR outside [`VOLATILE_GPR_MASK`]. Each GPR can
    /// also come back with another value. A GPR of [`VOLATILE_GPR_MASK`]
    /// can come back with another address in the stack, so the flow cannot
    /// place it.
    pub(super) fn called(&mut self) {
        for (&gpr, held) in &mut self.gprs {
            *held = if VOLATILE_GPR_MASK & gpr_bit(gpr) != 0 && held.offset.is_some() {
                StackRef::unplaced().or_other()
            } else {
                held.or_other()
            };
        }
    }

    /// The state after r1 moves by `by`.
    fn moved(&mut self, by: i64) {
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
    /// place, or can write r1 and can also leave it unchanged.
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
        self.r1_apart = false;
    }

    /// Joins `path`, the state that one path brings, into `self`, and
    /// returns whether `self` changed.
    ///
    /// The join takes `path` as a reached state, even when no join marked it
    /// so. The LR copies keep the state of each path from the default state.
    pub(super) fn join_path(&mut self, path: &Self) -> bool {
        if path.reached {
            return self.join(path);
        }
        self.join(&Self {
            reached: true,
            ..path.clone()
        })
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
        changed |= other.r1_apart && !self.r1_apart;
        self.r1_apart |= other.r1_apart;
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

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_stack_ref_tests.rs"]
mod tests;
