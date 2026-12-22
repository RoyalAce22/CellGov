//! Tracks each Raw SPU's interrupt state, configuration and PU interrupt mailbox register.
//! [`crate::thread_group::ThreadGroupTable`] keeps the limit that `sys_spu_initialize` sets.

use cellgov_event::UnitId;
use cellgov_mem::lanes::{self, source, LaneMap, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv2::spu::{pool, raw_spu};

/// Failure modes of the [`RawSpuTable`] operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RawSpuError {
    /// -> `CELL_ESRCH`: no Raw SPU has the id.
    #[error("unknown Raw SPU")]
    Unknown,
    /// -> `CELL_EAGAIN`: the Raw SPUs that exist already take the limit
    /// `sys_spu_initialize` set.
    #[error("no Raw SPU is left under the limit")]
    Exhausted,
    /// -> `CELL_EINVAL`: the class is not one a process may reach.
    #[error("interrupt class {class} is not 0 or 2")]
    InvalidClass {
        /// The class the call named.
        class: u32,
    },
    /// -> `CELL_EAGAIN`: the Raw SPU already has a tag for the class.
    #[error("the Raw SPU already has an interrupt tag for class {class}")]
    TagExists {
        /// The class the call named.
        class: u32,
    },
    /// Maps to `CELL_EINVAL` when the MFC has no page fault to recover.
    #[error("the Raw SPU is not stopped by a page fault")]
    NoPageFault,
}

/// One Raw SPU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawSpu {
    unit: UnitId,
    /// Per reachable class, in [`class_slot`] order: the interrupt tag,
    /// or 0 for none.
    tags: [u32; 2],
    /// Per reachable class: the interrupt mask.
    masks: [u64; 2],
    /// Per reachable class: the interrupt status.
    stats: [u64; 2],
    /// The `SPU_Cfg` word, [`raw_spu::CFG_MASK`] bits only.
    cfg: u32,
    /// The word the PU interrupt mailbox register holds.
    puint_mb: u32,
}

impl RawSpu {
    fn new(unit: UnitId) -> Self {
        Self {
            unit,
            tags: [0; 2],
            masks: [0; 2],
            stats: [0; 2],
            cfg: 0,
            puint_mb: 0,
        }
    }

    /// The runtime unit that runs this Raw SPU.
    pub fn unit(&self) -> UnitId {
        self.unit
    }
}

impl LaneValue for RawSpu {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.unit.raw());
        for slot in 0..2 {
            lanes.lane(2, slot as u64, u64::from(self.tags[slot]));
            lanes.lane(3, slot as u64, self.masks[slot]);
            lanes.lane(4, slot as u64, self.stats[slot]);
        }
        lanes.lane(5, 0, u64::from(self.cfg));
        lanes.lane(6, 0, u64::from(self.puint_mb));
    }
}

/// Maps an interrupt class that a process can use to its state index.
///
/// The table checks the class before the Raw SPU id.
///
/// Facts: `lv2.raw_spu.interrupt_class_gate`.
fn class_slot(class: u32) -> Result<usize, RawSpuError> {
    match class {
        raw_spu::CLASS_ERROR => Ok(0),
        raw_spu::CLASS_APPLICATION => Ok(1),
        _ => Err(RawSpuError::InvalidClass { class }),
    }
}

/// The Raw SPUs of the process, by id.
#[derive(Debug, Clone)]
pub struct RawSpuTable {
    spus: LaneMap<u32, RawSpu>,
    /// Interrupt tags created so far; the next tag derives from it.
    tags_minted: u32,
}

impl Default for RawSpuTable {
    fn default() -> Self {
        Self::new()
    }
}

impl RawSpuTable {
    /// An empty table.
    pub fn new() -> Self {
        Self {
            spus: LaneMap::new(source::RAW_SPU, u64::from),
            tags_minted: 0,
        }
    }

    /// The number of Raw SPUs that exist.
    pub fn len(&self) -> u32 {
        self.spus.len() as u32
    }

    /// Whether no Raw SPU exists.
    pub fn is_empty(&self) -> bool {
        self.spus.is_empty()
    }

    /// Returns the lowest free Raw SPU id.
    ///
    /// After a caller destroys a Raw SPU, the table can reuse its id.
    /// The console picks the lowest id that is free in the whole system. CellGov models one
    /// process, so its ids start at 0.
    ///
    /// # Errors
    ///
    /// Returns [`RawSpuError::Exhausted`] if the limit or id range has no room.
    ///
    /// Facts: `lv2.raw_spu.first_two_ids`, `lv2.raw_spu.reused_id`.
    pub fn free_id(&self, limit: u32) -> Result<u32, RawSpuError> {
        if self.len() >= limit {
            return Err(RawSpuError::Exhausted);
        }
        (0..pool::RAW_SPU_MAX)
            .find(|&id| !self.spus.contains_key(id))
            .ok_or(RawSpuError::Exhausted)
    }

    /// Enter the Raw SPU `id`, run by `unit`.
    pub fn insert(&mut self, id: u32, unit: UnitId) {
        self.spus.insert(id, RawSpu::new(unit));
    }

    /// Remove the Raw SPU `id` with its interrupt tags.
    ///
    /// # Errors
    /// [`RawSpuError::Unknown`] when no Raw SPU has the id.
    pub fn remove(&mut self, id: u32) -> Result<RawSpu, RawSpuError> {
        self.spus.remove(id).ok_or(RawSpuError::Unknown)
    }

    /// The Raw SPU `id`.
    ///
    /// # Errors
    /// [`RawSpuError::Unknown`] when no Raw SPU has the id.
    pub fn get(&self, id: u32) -> Result<&RawSpu, RawSpuError> {
        self.spus.get(id).ok_or(RawSpuError::Unknown)
    }

    /// Every Raw SPU's id and unit, in id order.
    pub fn units(&self) -> impl Iterator<Item = (u32, UnitId)> + '_ {
        self.spus.iter().map(|(id, spu)| (id, spu.unit))
    }

    /// Whether the Raw SPU `id` exists and takes calls for `class`.
    ///
    /// # Errors
    /// [`RawSpuError::InvalidClass`], then [`RawSpuError::Unknown`].
    pub fn check_class(&self, id: u32, class: u32) -> Result<(), RawSpuError> {
        class_slot(class)?;
        self.get(id).map(|_| ())
    }

    /// Creates one interrupt tag per Raw SPU and class.
    ///
    /// The high byte carries [`raw_spu::INTERRUPT_TAG_KIND`]. CellGov encodes its
    /// tag counter in steps of [`raw_spu::INTERRUPT_TAG_STEP`]. The low bits of a console tag
    /// differ, because the whole system advances the console's counter.
    ///
    /// # Errors
    ///
    /// The checks report the first applicable error in this order:
    ///
    /// 1. [`RawSpuError::InvalidClass`] if the class is invalid.
    /// 2. [`RawSpuError::Unknown`] if the id is unknown.
    /// 3. [`RawSpuError::TagExists`] if the class already has a tag.
    pub fn create_interrupt_tag(&mut self, id: u32, class: u32) -> Result<u32, RawSpuError> {
        let slot = class_slot(class)?;
        let mut spu = self.spus.get_mut(id).ok_or(RawSpuError::Unknown)?;
        if spu.tags[slot] != 0 {
            return Err(RawSpuError::TagExists { class });
        }
        self.tags_minted = self.tags_minted.wrapping_add(1);
        let tag = raw_spu::INTERRUPT_TAG_KIND
            | (self.tags_minted.wrapping_mul(raw_spu::INTERRUPT_TAG_STEP) & 0x00FF_FF00);
        spu.tags[slot] = tag;
        Ok(tag)
    }

    /// Set the interrupt mask of `class` for the Raw SPU `id`.
    ///
    /// # Errors
    /// [`RawSpuError::InvalidClass`], then [`RawSpuError::Unknown`].
    pub fn set_int_mask(&mut self, id: u32, class: u32, mask: u64) -> Result<(), RawSpuError> {
        let slot = class_slot(class)?;
        let mut spu = self.spus.get_mut(id).ok_or(RawSpuError::Unknown)?;
        spu.masks[slot] = mask;
        Ok(())
    }

    /// The interrupt mask of `class` for the Raw SPU `id`.
    ///
    /// # Errors
    /// [`RawSpuError::InvalidClass`], then [`RawSpuError::Unknown`].
    pub fn int_mask(&self, id: u32, class: u32) -> Result<u64, RawSpuError> {
        let slot = class_slot(class)?;
        Ok(self.get(id)?.masks[slot])
    }

    /// Clears the interrupt status bits that `stat` sets.
    ///
    /// [CBEA p:273 s:21.7] Writing 1 clears the bit. Writing 0 leaves it unchanged.
    ///
    /// # Errors
    ///
    /// 1. [`RawSpuError::InvalidClass`] if the class is invalid.
    /// 2. [`RawSpuError::Unknown`] if the id is unknown.
    pub fn clear_int_stat(&mut self, id: u32, class: u32, stat: u64) -> Result<(), RawSpuError> {
        let slot = class_slot(class)?;
        let mut spu = self.spus.get_mut(id).ok_or(RawSpuError::Unknown)?;
        spu.stats[slot] &= !stat;
        Ok(())
    }

    /// Latches interrupt status bits until [`Self::clear_int_stat`] clears them.
    ///
    /// [CBEA p:273 s:21.7] An interrupt event sets its status bit.
    ///
    /// # Errors
    ///
    /// 1. [`RawSpuError::InvalidClass`] if the class is invalid.
    /// 2. [`RawSpuError::Unknown`] if the id is unknown.
    pub fn raise_int_stat(&mut self, id: u32, class: u32, stat: u64) -> Result<(), RawSpuError> {
        let slot = class_slot(class)?;
        let mut spu = self.spus.get_mut(id).ok_or(RawSpuError::Unknown)?;
        spu.stats[slot] |= stat;
        Ok(())
    }

    /// Returns the latched interrupt status, with the mailbox threshold bit set on every class 2 read.
    ///
    /// # Errors
    ///
    /// 1. [`RawSpuError::InvalidClass`] if the class is invalid.
    /// 2. [`RawSpuError::Unknown`] if the id is unknown.
    pub fn int_stat(&self, id: u32, class: u32) -> Result<u64, RawSpuError> {
        let slot = class_slot(class)?;
        let level = if class == raw_spu::CLASS_APPLICATION {
            raw_spu::INT_STAT_MAILBOX_THRESHOLD
        } else {
            0
        };
        Ok(self.get(id)?.stats[slot] | level)
    }

    /// Write the `SPU_Cfg` word of the Raw SPU `id`; only the
    /// [`raw_spu::CFG_MASK`] bits stay.
    ///
    /// # Errors
    /// [`RawSpuError::Unknown`].
    pub fn set_cfg(&mut self, id: u32, value: u32) -> Result<(), RawSpuError> {
        let mut spu = self.spus.get_mut(id).ok_or(RawSpuError::Unknown)?;
        spu.cfg = value & raw_spu::CFG_MASK;
        Ok(())
    }

    /// The `SPU_Cfg` word of the Raw SPU `id`.
    ///
    /// # Errors
    /// [`RawSpuError::Unknown`].
    pub fn cfg(&self, id: u32) -> Result<u32, RawSpuError> {
        Ok(self.get(id)?.cfg)
    }

    /// Returns the last word that the PU interrupt mailbox register held.
    ///
    /// The syscall reads this value when the mailbox is empty.
    /// CellGov initializes the value to zero.
    ///
    /// # Errors
    ///
    /// Returns [`RawSpuError::Unknown`] if the id is unknown.
    ///
    /// Facts: `lv2.raw_spu.puint_initial_capture`, `lv2.raw_spu.puint_empty_read`.
    pub fn puint_mb(&self, id: u32) -> Result<u32, RawSpuError> {
        Ok(self.get(id)?.puint_mb)
    }

    /// Load `word`, a message a read took from the interrupt mailbox,
    /// into the PU interrupt mailbox register of the Raw SPU `id`.
    ///
    /// # Errors
    /// [`RawSpuError::Unknown`].
    pub fn set_puint_mb(&mut self, id: u32, word: u32) -> Result<(), RawSpuError> {
        let mut spu = self.spus.get_mut(id).ok_or(RawSpuError::Unknown)?;
        spu.puint_mb = word;
        Ok(())
    }

    /// Checks the Raw SPU ID for a page-fault recovery request.
    ///
    /// # Errors
    ///
    /// 1. [`RawSpuError::Unknown`] if the id is unknown.
    /// 2. [`RawSpuError::NoPageFault`] for a known id, since CellGov raises no MFC page faults.
    pub fn recover_page_fault(&self, id: u32) -> Result<(), RawSpuError> {
        self.get(id)?;
        Err(RawSpuError::NoPageFault)
    }

    /// The table's partial of the sync-state sum: the Raw SPUs and the
    /// tag counter.
    pub fn sync_partial(&self) -> u128 {
        self.spus.partial().wrapping_add(self.counter_term())
    }

    /// [`Self::sync_partial`] computed from every entry.
    pub fn sync_partial_from_scratch(&self) -> u128 {
        self.spus
            .partial_from_scratch()
            .wrapping_add(self.counter_term())
    }

    /// The tag counter's term; a process that never created a tag adds
    /// nothing.
    fn counter_term(&self) -> u128 {
        if self.tags_minted == 0 {
            0
        } else {
            lanes::value_term(source::RAW_SPU_TAGS, 0, &self.tags_minted)
        }
    }
}

#[cfg(test)]
#[path = "tests/raw_spu_tests.rs"]
mod tests;
