//! The origins of a lost mark: the drops of `JoinFlow` whose constants a
//! lost register can hold.

use std::rc::Rc;

/// The most drop ids that one lost mark names.
///
/// A mark keeps the smallest ids of its origins. These are the smallest
/// ids of the union of every path's origins, so a join of capped marks
/// gives the same mark as a join of the full ones.
const ORIGIN_LIMIT: usize = 16;

/// The drops whose constants a lost register can hold.
///
/// A drop id is the index of the drop in the record of one `JoinFlow`
/// run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Origins {
    /// The smallest drop ids, in ascending order, at most
    /// [`ORIGIN_LIMIT`] of them.
    drops: Rc<[u32]>,
    /// Whether the register can also hold a constant of a drop that
    /// `drops` does not name.
    more: bool,
    /// What the words on the way computed from a dropped constant.
    steps: Steps,
    /// The address of the add of a counted loop whose step the values of
    /// the drops already hold, or `None`.
    ///
    /// Only a mark of one counted drop has it. That add keeps such a mark
    /// unstepped, as [`Self::added`] states.
    absorbs: Option<u64>,
}

/// What the words on the way to a register computed from the dropped
/// constants of its lost mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Steps {
    /// Each value is a dropped constant.
    Unstepped,
    /// Each value is a dropped constant plus `k` times this constant,
    /// with `k` from 0. The constant is not 0.
    By(i64),
    /// A value can be any value that a word computed from a dropped
    /// constant.
    Any,
}

impl Steps {
    /// Whether each value that `other` allows, `self` allows too.
    fn holds(self, other: Self) -> bool {
        self == other || self == Self::Any || other == Self::Unstepped
    }

    /// The steps that allow each value of `self` and of `other`.
    ///
    /// Two different constant steps give [`Steps::Any`]: the sums of both
    /// are not one progression.
    fn join(self, other: Self) -> Self {
        if self.holds(other) {
            self
        } else if other.holds(self) {
            other
        } else {
            Self::Any
        }
    }
}

impl Origins {
    /// The origins of a register that the drop `drop` marks.
    pub(super) fn of(drop: u32) -> Self {
        Self {
            drops: Rc::from([drop]),
            more: false,
            steps: Steps::Unstepped,
            absorbs: None,
        }
    }

    /// The origins of a register that the counted drop `drop` marks,
    /// where `at` is the address of the add of the loop.
    ///
    /// The values of a counted drop hold each sum that the add of the loop
    /// gives on each pass, so that add keeps the mark unstepped.
    pub(super) fn counted(drop: u32, at: u64) -> Self {
        Self {
            absorbs: Some(at),
            ..Self::of(drop)
        }
    }

    /// The origins of a register that can hold a dropped constant of a
    /// drop that the record does not name.
    pub(super) fn unnamed() -> Self {
        Self {
            drops: Rc::from([]),
            more: true,
            steps: Steps::Unstepped,
            absorbs: None,
        }
    }

    /// The origins of a value that a word computes from a register with
    /// these origins, when the word does not copy the value unchanged and
    /// does not add a constant to it.
    pub(super) fn stepped(&self) -> Self {
        Self {
            steps: Steps::Any,
            absorbs: None,
            ..self.clone()
        }
    }

    /// The origins of a value that the word at `at` computes by adding
    /// `add` to a register with these origins.
    ///
    /// These rules give the steps of the result:
    /// - an add of 0 copies the value;
    /// - the add that the mark absorbs keeps the mark unstepped;
    /// - a first add, or an add of the step that the mark holds, keeps one
    ///   progression;
    /// - any other add gives [`Steps::Any`].
    pub(super) fn added(&self, add: i64, at: u64) -> Self {
        let steps = match self.steps {
            _ if add == 0 => self.steps,
            Steps::Unstepped if self.absorbs == Some(at) => self.steps,
            Steps::Unstepped => Steps::By(add),
            Steps::By(step) if step == add => self.steps,
            Steps::By(_) | Steps::Any => Steps::Any,
        };
        Self {
            steps,
            absorbs: self.absorbs.filter(|_| steps == Steps::Unstepped),
            ..self.clone()
        }
    }

    /// The origins of a register with these origins that can also hold a
    /// value for which the scan keeps no constant and no lost mark.
    ///
    /// A word that the scan does not follow can step a dropped constant
    /// into such a value. So a mark stepped by one constant becomes
    /// [`Steps::Any`], and so does a mark that absorbs an add. Any other
    /// unstepped mark stays as it is.
    pub(super) fn without_one_step(&self) -> Self {
        match self.steps {
            Steps::By(_) => self.stepped(),
            Steps::Unstepped if self.absorbs.is_some() => self.stepped(),
            Steps::Unstepped | Steps::Any => self.clone(),
        }
    }

    /// The origins of a register with these origins that enters a counted
    /// loop whose add is at `at`.
    ///
    /// The values of the drop hold the sums of one run of the loop only.
    /// So a mark that absorbs that add and enters the loop again becomes
    /// [`Steps::Any`].
    fn entering(&self, at: u64) -> Self {
        if self.absorbs == Some(at) {
            self.stepped()
        } else {
            self.clone()
        }
    }

    /// Whether the register can hold a value that a word computed from a
    /// dropped constant, other than an unchanged copy of it.
    pub(super) fn is_stepped(&self) -> bool {
        self.steps != Steps::Unstepped
    }

    /// What the words on the way computed from a dropped constant.
    pub(super) fn steps(&self) -> Steps {
        self.steps
    }

    /// The drop ids that the mark names, in ascending order.
    pub(super) fn drops(&self) -> &[u32] {
        &self.drops
    }

    /// Whether the register can also hold a constant of a drop that
    /// [`Self::drops`] does not name.
    pub(super) fn has_more(&self) -> bool {
        self.more
    }

    /// The origins of `self` and of `other`.
    pub(super) fn union(&self, other: &Self) -> Self {
        if self.holds_all(other) {
            return self.clone();
        }
        if other.holds_all(self) {
            return other.clone();
        }
        let mut drops: Vec<u32> = [&self.drops[..], &other.drops[..]].concat();
        drops.sort_unstable();
        drops.dedup();
        let more = self.more || other.more || drops.len() > ORIGIN_LIMIT;
        drops.truncate(ORIGIN_LIMIT);
        Self {
            drops: drops.into(),
            more,
            steps: self.steps.join(other.steps),
            absorbs: self.absorbs.filter(|_| self.absorbs == other.absorbs),
        }
    }

    /// Whether the union of `self` and `other` is `self`.
    ///
    /// `self` holds a drop when it names the drop, or when it names
    /// [`ORIGIN_LIMIT`] drops and has more, and the drop is above each
    /// of them. A mark that absorbs an add holds only a mark that absorbs
    /// the same add.
    fn holds_all(&self, other: &Self) -> bool {
        if (!self.more && other.more)
            || !self.steps.holds(other.steps)
            || self.absorbs.is_some_and(|_| self.absorbs != other.absorbs)
        {
            return false;
        }
        if Rc::ptr_eq(&self.drops, &other.drops) {
            return true;
        }
        let above = match self.drops.last() {
            Some(&last) if self.more && self.drops.len() == ORIGIN_LIMIT => last,
            _ => u32::MAX,
        };
        other
            .drops
            .iter()
            .all(|drop| *drop > above || self.drops.binary_search(drop).is_ok())
    }
}

/// Joins the origins `path` into `own`, and returns whether `own`
/// changed.
pub(super) fn join_origins(own: &mut Option<Origins>, path: Option<&Origins>) -> bool {
    let Some(path) = path else {
        return false;
    };
    let joined = match own {
        Some(own) if own.holds_all(path) => return false,
        Some(own) => own.union(path),
        None => path.clone(),
    };
    *own = Some(joined);
    true
}

/// The origins of each lost GPR, by GPR number in ascending order.
///
/// A GPR that the list does not hold is not lost.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct LostGprs(Vec<(u8, Origins)>);

impl LostGprs {
    /// The origins of `gpr`, or `None` when it is not lost.
    pub(super) fn get(&self, gpr: u8) -> Option<&Origins> {
        let at = self.0.binary_search_by_key(&gpr, |&(own, _)| own).ok()?;
        Some(&self.0[at].1)
    }

    /// Sets the origins of `gpr`. `None` clears its mark.
    pub(super) fn set(&mut self, gpr: u8, origins: Option<Origins>) {
        match (self.0.binary_search_by_key(&gpr, |&(own, _)| own), origins) {
            (Ok(at), Some(origins)) => self.0[at].1 = origins,
            (Ok(at), None) => {
                self.0.remove(at);
            }
            (Err(at), Some(origins)) => self.0.insert(at, (gpr, origins)),
            (Err(_), None) => {}
        }
    }

    /// Clears the mark of each GPR `n` whose bit `n` of `gprs` is set.
    pub(super) fn forget(&mut self, gprs: u32) {
        if gprs != 0 && !self.0.is_empty() {
            self.0
                .retain(|&(gpr, _)| gprs.checked_shr(u32::from(gpr)).unwrap_or(0) & 1 == 0);
        }
    }

    /// Makes the mark of each GPR `n` whose bit `n` of `gprs` is set
    /// keep no single step, as [`Origins::without_one_step`] gives it.
    pub(super) fn forget_steps(&mut self, gprs: u32) {
        if gprs == 0 {
            return;
        }
        for (gpr, origins) in &mut self.0 {
            if gprs.checked_shr(u32::from(*gpr)).unwrap_or(0) & 1 != 0 {
                *origins = origins.without_one_step();
            }
        }
    }

    /// Gives the mark of `gpr` as [`Origins::entering`] gives it for the
    /// counted loop whose add is at `at`.
    pub(super) fn enter_counted(&mut self, gpr: u8, at: u64) {
        if let Some(origins) = self.get(gpr) {
            let entering = origins.entering(at);
            self.set(gpr, Some(entering));
        }
    }

    /// Joins `origins` into the origins of `gpr`, and returns whether
    /// they changed.
    pub(super) fn join_gpr(&mut self, gpr: u8, origins: &Origins) -> bool {
        let mut own = self.get(gpr).cloned();
        if !join_origins(&mut own, Some(origins)) {
            return false;
        }
        self.set(gpr, own);
        true
    }

    /// Joins the marks of `other` into `self`, and returns whether
    /// `self` changed.
    pub(super) fn join(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for (gpr, origins) in &other.0 {
            changed |= self.join_gpr(*gpr, origins);
        }
        changed
    }
}
