//! Device DMA windows: the ranges of guest memory that a device reads and
//! writes at bus addresses.
//!
//! The hypervisor maps memory of the partition at bus addresses of a
//! device. Each mapping is one window from a range of bus addresses of
//! one device to the real addresses of the same length. The windows are
//! guest state, so the content hash covers them. Only the hypervisor's
//! answers change them ([`GuestMemory::apply_dma_window_change`]).
//!
//! Each window carries a generation. The memory gives a window a new
//! generation in these cases:
//! - a committed write overlaps the real addresses of the window;
//! - the hypervisor changes a window of the same device.
//!
//! The removal of a window ends its generation. No two windows share a
//! generation, and the memory never gives the same generation twice
//! between two calls of [`GuestMemory::reset_for_reuse`]. So
//! a rule that records a generation can later tell whether the memory
//! behind the window changed. In the same change, the memory gives each
//! generation that it ended to the expiry of each register file.
//!
//! A register rule gets a [`DmaView`]. The view reads committed memory
//! through the windows, as the device reads it. It changes nothing.

use super::{GuestMemory, MemError, RegionAccess, RegisterChange};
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
    /// the window's real addresses. A write of no byte writes none, and
    /// no write writes a byte of a window of no byte.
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
    /// The hypervisor removed the window that starts at `bus_address` of
    /// the device.
    Unmap {
        /// The bus id.
        bus: u64,
        /// The device id on the bus.
        device: u64,
        /// The bus address of the window's first byte.
        bus_address: u64,
    },
    /// The hypervisor removed each window of the device.
    Close {
        /// The bus id.
        bus: u64,
        /// The device id on the bus.
        device: u64,
    },
}

/// The generation that [`DmaView::window_generation`] gives a window that
/// an earlier write of the batch overlaps. No window holds it.
pub const DMA_GENERATION_PENDING: u64 = 0;

/// A read-only view of committed memory through the DMA windows.
///
/// The view of a store that the commit validates also holds the earlier
/// writes of the store's batch. The apply lands those writes before the
/// store, so the validation and the apply read the same bytes.
#[derive(Debug, Clone, Copy)]
pub struct DmaView<'a> {
    mem: &'a GuestMemory,
    /// The writes of the batch before the store, in stage order.
    earlier: &'a [StagedWrite],
}

impl DmaView<'_> {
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
        // A later write of the batch lands over an earlier one.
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
    ///
    /// The generation of a window that an earlier write of the batch
    /// overlaps is [`DMA_GENERATION_PENDING`]. The apply gives that window
    /// a new generation before the store, which the validation cannot
    /// know.
    pub fn window_generation(
        &self,
        bus: u64,
        device: u64,
        bus_address: u64,
    ) -> Option<(DmaWindow, u64)> {
        let (window, _) = self.window_of(bus, device, bus_address)?;
        let generation = self.mem.dma_windows.get(window)?;
        let generation = if self.overlapped_earlier(window) {
            DMA_GENERATION_PENDING
        } else {
            *generation
        };
        Some((*window, generation))
    }

    /// Whether a window of the device holds `generation`, and no earlier
    /// write of the batch overlaps that window.
    pub fn generation_holds(&self, bus: u64, device: u64, generation: u64) -> bool {
        self.device_windows(bus, device)
            .any(|(w, &g)| g == generation && !self.overlapped_earlier(w))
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

    /// The windows of the device, with their generations.
    fn device_windows(
        &self,
        bus: u64,
        device: u64,
    ) -> impl Iterator<Item = (&DmaWindow, &u64)> + '_ {
        self.mem
            .dma_windows
            .iter()
            .filter(move |(w, _)| w.bus == bus && w.device == device)
    }

    /// Whether an earlier write of the batch writes a byte of `window`.
    fn overlapped_earlier(&self, window: &DmaWindow) -> bool {
        self.earlier
            .iter()
            .any(|w| window.written_by(w.range.start().raw(), w.range.length()))
    }

    /// The real address of the word at `bus_address` of the device, or
    /// `None` when no window of the device holds all 4 bytes of it.
    fn real_of(&self, bus: u64, device: u64, bus_address: u64) -> Option<u64> {
        self.window_of(bus, device, bus_address)
            .map(|(_, real)| real)
    }

    /// The first window of the device that holds all 4 bytes of the word
    /// at `bus_address`, and the real address of the word.
    fn window_of(&self, bus: u64, device: u64, bus_address: u64) -> Option<(&DmaWindow, u64)> {
        self.mem.dma_windows.keys().find_map(|w| {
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
        self.dma_view_after(&[])
    }

    /// The view of this memory through its DMA windows, after the writes
    /// of `earlier` in order.
    pub(crate) fn dma_view_after<'a>(&'a self, earlier: &'a [StagedWrite]) -> DmaView<'a> {
        DmaView { mem: self, earlier }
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
        if let Some(real) = self.unsettled_by(&[], &[change]) {
            return Err(MemError::RegisterWindowChangeUnsettled { real, bus, device });
        }
        let ended: Vec<u64> = self
            .dma_windows
            .iter()
            .filter(|(w, _)| same_device(w, bus, device))
            .map(|(_, &generation)| generation)
            .collect();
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
            } => {
                self.dma_windows
                    .retain(|w, _| !same_device(w, bus, device) || w.bus_address != bus_address);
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
        self.expire_registers(&RegisterChange {
            ended: &ended,
            written: &[],
            remapped: &[(bus, device)],
        });
        self.cached_hash.set(None);
        Ok(())
    }

    /// Give each DMA window that a committed write over `range` overlaps
    /// a new generation, then run the expiry of each register file with
    /// the generations that the write ended.
    pub(crate) fn renew_written_windows(&mut self, range: ByteRange) {
        let (start, length) = (range.start().raw(), range.length());
        let clock = &mut self.dma_clock;
        let mut ended = Vec::new();
        for (_, generation) in self
            .dma_windows
            .iter_mut()
            .filter(|(w, _)| w.written_by(start, length))
        {
            ended.push(*generation);
            *clock += 1;
            *generation = *clock;
        }
        self.expire_registers(&RegisterChange {
            ended: &ended,
            written: &[range],
            remapped: &[],
        });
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
