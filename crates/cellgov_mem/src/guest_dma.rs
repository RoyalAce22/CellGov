//! DMA windows map a device's bus addresses to real addresses in its partition.
//!
//! The content hash covers the windows and their generations. An overlapping
//! committed write or a [mapping change](GuestMemory::apply_dma_window_change)
//! can end a generation and trigger register expiry. A removed window's
//! generation also ends. Generations are unique between calls to
//! [`GuestMemory::reset_for_reuse`].

use std::collections::BTreeMap;

use super::{ChangeSettlement, GuestMemory, MemError, RegionAccess, RegisterTick};
use crate::range::ByteRange;
use crate::staging::StagedWrite;

/// One range of bus addresses of a device, and the real addresses that it
/// maps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DmaWindow {
    /// The bus id.
    pub bus: u64,
    /// The device id on the bus.
    pub device: u64,
    /// The bus address of the window's first byte.
    pub bus_address: u64,
    /// The real address of the window's first byte.
    pub real: u64,
    /// The length in bytes.
    pub length: u64,
}

impl DmaWindow {
    /// Whether the write over `[start, start + length)` writes a byte of
    /// the window's real addresses. A write of zero length and a window of
    /// zero length never overlap.
    pub(crate) fn written_by(&self, start: u64, length: u64) -> bool {
        let end = start.saturating_add(length);
        length != 0
            && self.length != 0
            && start < self.real.saturating_add(self.length)
            && self.real < end
    }
}

/// A change to the DMA windows of the partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmaWindowChange {
    /// The hypervisor mapped this window.
    Map(DmaWindow),
    /// The hypervisor removed each window of the device that starts in the
    /// `length` bytes at `bus_address`.
    Unmap {
        /// The bus id.
        bus: u64,
        /// The device id on the bus.
        device: u64,
        /// The bus address of the range's first byte.
        bus_address: u64,
        /// The length of the range in bytes.
        length: u64,
    },
    /// The hypervisor removed each window of the device.
    Close {
        /// The bus id.
        bus: u64,
        /// The device id on the bus.
        device: u64,
    },
}

/// A read-only view of committed memory through the DMA windows.
///
/// During store validation, the view includes earlier writes from the same
/// batch and their effects on window generations.
#[derive(Debug, Clone, Copy)]
pub struct DmaView<'a> {
    mem: &'a GuestMemory,
    /// The writes of the batch before the store, in stage order.
    earlier: &'a [StagedWrite],
    /// The generation of each window after the writes of `earlier`.
    generations: &'a BTreeMap<DmaWindow, u64>,
}

impl DmaView<'_> {
    /// The guest time of the memory ([`GuestMemory::set_register_tick`]).
    pub fn tick(&self) -> RegisterTick {
        self.mem.register_tick
    }

    /// The big-endian word at `bus_address` of device `device` of bus
    /// `bus`.
    ///
    /// Returns `None` when one of these holds:
    /// - no window of the device holds all 4 bytes of the word;
    /// - no `ReadWrite` region holds all 4 bytes at the real address.
    pub fn read_be_u32(&self, bus: u64, device: u64, bus_address: u64) -> Option<u32> {
        let real = self.real_of(bus, device, bus_address)?;
        let region = self.mem.containing_region(real, 4)?;
        if region.access() != RegionAccess::ReadWrite {
            return None;
        }
        let at = usize::try_from(real - region.base()).ok()?;
        let mut word: [u8; 4] = region
            .bytes()
            .get(at..at.checked_add(4)?)?
            .try_into()
            .ok()?;
        for w in self.earlier {
            let start = w.range.start().raw();
            for (byte, addr) in word.iter_mut().zip(real..) {
                let at = addr
                    .checked_sub(start)
                    .and_then(|o| usize::try_from(o).ok());
                if let Some(&b) = at.and_then(|o| w.bytes.as_slice().get(o)) {
                    *byte = b;
                }
            }
        }
        Some(u32::from_be_bytes(word))
    }

    /// The window that [`Self::read_be_u32`] reads the word at
    /// `bus_address` of the device through, with its generation. Returns
    /// `None` when no window of the device holds all 4 bytes of the word.
    pub fn window_generation(
        &self,
        bus: u64,
        device: u64,
        bus_address: u64,
    ) -> Option<(DmaWindow, u64)> {
        let (window, _) = self.window_of(bus, device, bus_address)?;
        let generation = self.generations.get(window)?;
        Some((*window, *generation))
    }

    /// Whether a window of the device holds `generation`.
    pub fn generation_holds(&self, bus: u64, device: u64, generation: u64) -> bool {
        self.device_windows(bus, device)
            .any(|(_, &g)| g == generation)
    }

    /// The real address of the word at `bus_address` of the device, or
    /// `None` when no window of the device holds all 4 bytes of it.
    pub fn real_address(&self, bus: u64, device: u64, bus_address: u64) -> Option<u64> {
        self.real_of(bus, device, bus_address)
    }

    /// Whether an earlier write of the batch writes a byte of `range`.
    pub fn written_earlier(&self, range: ByteRange) -> bool {
        self.earlier.iter().any(|w| w.range.overlaps(range))
    }

    /// Whether a device owns a byte of the `length` bytes at the real
    /// address `real` ([`crate::RegisterOwned`]).
    ///
    /// Device writes to owned bytes leave window generations unchanged.
    /// A generation therefore gives no guarantee about the value of an owned byte.
    /// The view uses the ownership from the last commit.
    pub fn owned(&self, real: u64, length: u64) -> bool {
        self.mem.owned_in(real, length).is_some()
    }

    /// The windows of the device, with their generations.
    fn device_windows(
        &self,
        bus: u64,
        device: u64,
    ) -> impl Iterator<Item = (&DmaWindow, &u64)> + '_ {
        self.generations
            .iter()
            .filter(move |(w, _)| w.bus == bus && w.device == device)
    }

    /// As [`Self::real_address`].
    fn real_of(&self, bus: u64, device: u64, bus_address: u64) -> Option<u64> {
        self.window_of(bus, device, bus_address)
            .map(|(_, real)| real)
    }

    /// The first window of the device that holds all 4 bytes of the word
    /// at `bus_address`, and the real address of the word.
    fn window_of(&self, bus: u64, device: u64, bus_address: u64) -> Option<(&DmaWindow, u64)> {
        self.generations.keys().find_map(|w| {
            let offset = bus_address.checked_sub(w.bus_address)?;
            let held = w.bus == bus
                && w.device == device
                && offset.checked_add(4).is_some_and(|end| end <= w.length);
            held.then(|| w.real.checked_add(offset).map(|real| (w, real)))
                .flatten()
        })
    }
}

impl GuestMemory {
    /// The view of this memory through its DMA windows.
    pub fn dma_view(&self) -> DmaView<'_> {
        self.dma_view_after(&[], &self.dma_windows)
    }

    /// The view of this memory through its DMA windows, after the writes
    /// of `earlier` in order. `generations` holds the generation of each
    /// window after those writes.
    pub(crate) fn dma_view_after<'a>(
        &'a self,
        earlier: &'a [StagedWrite],
        generations: &'a BTreeMap<DmaWindow, u64>,
    ) -> DmaView<'a> {
        DmaView {
            mem: self,
            earlier,
            generations,
        }
    }

    /// Give each window of `generations` that a write over `range`
    /// overlaps the next generation of `clock`. Returns the generations
    /// that the write ended, in the order of the windows.
    pub(crate) fn renew_generations(
        generations: &mut BTreeMap<DmaWindow, u64>,
        clock: &mut u64,
        range: ByteRange,
    ) -> Vec<u64> {
        let (start, length) = (range.start().raw(), range.length());
        Self::renew_generations_where(generations, clock, |w| w.written_by(start, length))
    }

    /// Give each window of `generations` that `written` accepts the next
    /// generation of `clock`. Returns the generations that the write
    /// ended, in the order of the windows.
    pub(crate) fn renew_generations_where(
        generations: &mut BTreeMap<DmaWindow, u64>,
        clock: &mut u64,
        written: impl Fn(&DmaWindow) -> bool,
    ) -> Vec<u64> {
        let mut ended = Vec::new();
        for (_, generation) in generations.iter_mut().filter(|(w, _)| written(w)) {
            ended.push(*generation);
            *clock += 1;
            *generation = *clock;
        }
        ended
    }

    /// The DMA windows, in the order of bus, device and bus address.
    pub fn dma_windows(&self) -> impl Iterator<Item = &DmaWindow> {
        self.dma_windows.keys()
    }

    /// Apply `change` to the DMA windows.
    ///
    /// A `Map` replaces the window that starts at the same bus address of
    /// the same device. An `Unmap` or a `Close` that matches no window
    /// removes nothing. Each window of the device that the change keeps
    /// or maps gets a new generation. The change ends the generation of
    /// each window that the device held before it, and runs the expiry of
    /// each register file ([`crate::RegisterExpiry`]).
    ///
    /// # Errors
    ///
    /// Returns [`MemError::RegisterWindowChangeUnsettled`] when a register
    /// file cannot settle the change ([`Self::unsettled_by`]). The memory
    /// and the cached hash then stay unchanged.
    pub fn apply_dma_window_change(&mut self, change: DmaWindowChange) -> Result<(), MemError> {
        let same_device = |w: &DmaWindow, bus: u64, device: u64| w.bus == bus && w.device == device;
        let (bus, device) = match change {
            DmaWindowChange::Map(window) => (window.bus, window.device),
            DmaWindowChange::Unmap { bus, device, .. } | DmaWindowChange::Close { bus, device } => {
                (bus, device)
            }
        };
        let settled = match self.settle_change(&[], &[change]) {
            ChangeSettlement::Settled(settled) => settled,
            ChangeSettlement::Unsettled { real } => {
                return Err(MemError::RegisterWindowChangeUnsettled { real, bus, device });
            }
        };
        match change {
            DmaWindowChange::Map(window) => {
                self.dma_windows.retain(|w, _| {
                    !same_device(w, window.bus, window.device)
                        || w.bus_address != window.bus_address
                });
                self.dma_windows.insert(window, 0);
            }
            DmaWindowChange::Unmap {
                bus,
                device,
                bus_address,
                length,
            } => {
                self.dma_windows.retain(|w, _| {
                    let removed = w
                        .bus_address
                        .checked_sub(bus_address)
                        .is_some_and(|offset| offset < length);
                    !same_device(w, bus, device) || !removed
                });
            }
            DmaWindowChange::Close { bus, device } => {
                self.dma_windows.retain(|w, _| !same_device(w, bus, device));
            }
        }
        let clock = &mut self.dma_clock;
        for (_, generation) in self
            .dma_windows
            .iter_mut()
            .filter(|(w, _)| same_device(w, bus, device))
        {
            *clock += 1;
            *generation = *clock;
        }
        self.install_settlement(settled);
        self.cached_hash.set(None);
        Ok(())
    }

    /// Give each DMA window that a committed write over `range` overlaps
    /// a new generation. The caller installs the register words that
    /// settle the write.
    pub(crate) fn renew_written_windows(&mut self, range: ByteRange) {
        Self::renew_generations(&mut self.dma_windows, &mut self.dma_clock, range);
    }

    /// Feed the count of DMA windows, then each window's fields and its
    /// generation, to `hasher`. A memory with no window feeds nothing.
    pub(crate) fn hash_dma_windows(&self, hasher: &mut crate::hash::Fnv1aHasher) {
        if self.dma_windows.is_empty() {
            return;
        }
        hasher.write(&(self.dma_windows.len() as u64).to_le_bytes());
        for (w, generation) in &self.dma_windows {
            for field in [
                w.bus,
                w.device,
                w.bus_address,
                w.real,
                w.length,
                *generation,
            ] {
                hasher.write(&field.to_le_bytes());
            }
        }
    }
}
