//! Device DMA windows: the ranges of guest memory that a device reads and
//! writes at bus addresses.
//!
//! The hypervisor maps memory of the partition at bus addresses of a
//! device. Each mapping is one window from a range of bus addresses of
//! one device to the real addresses of the same length. The windows are
//! guest state, so the content hash covers them. Only the hypervisor's
//! answers change them ([`GuestMemory::apply_dma_window_change`]).
//!
//! A register rule gets a [`DmaView`]. The view reads committed memory
//! through the windows, as the device reads it. It changes nothing.

use super::{GuestMemory, RegionAccess};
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

    /// The real address of the word at `bus_address` of the device, or
    /// `None` when no window of the device holds all 4 bytes of it.
    fn real_of(&self, bus: u64, device: u64, bus_address: u64) -> Option<u64> {
        self.mem.dma_windows.iter().find_map(|w| {
            let offset = bus_address.checked_sub(w.bus_address)?;
            let held = w.bus == bus
                && w.device == device
                && offset.checked_add(4).is_some_and(|end| end <= w.length);
            held.then(|| w.real.checked_add(offset)).flatten()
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
        self.dma_windows.iter()
    }

    /// Apply `change` to the DMA windows.
    ///
    /// A `Map` replaces the window that starts at the same bus address of
    /// the same device. An `Unmap` or a `Close` that matches no window
    /// changes nothing.
    pub fn apply_dma_window_change(&mut self, change: DmaWindowChange) {
        let same_device = |w: &DmaWindow, bus: u64, device: u64| w.bus == bus && w.device == device;
        match change {
            DmaWindowChange::Map(window) => {
                self.dma_windows.retain(|w| {
                    !same_device(w, window.bus, window.device)
                        || w.bus_address != window.bus_address
                });
                self.dma_windows.insert(window);
            }
            DmaWindowChange::Unmap {
                bus,
                device,
                bus_address,
            } => {
                self.dma_windows
                    .retain(|w| !same_device(w, bus, device) || w.bus_address != bus_address);
            }
            DmaWindowChange::Close { bus, device } => {
                self.dma_windows.retain(|w| !same_device(w, bus, device));
            }
        }
        self.cached_hash.set(None);
    }

    /// Feed the count of DMA windows, then each window's fields, to
    /// `hasher`. A memory with no window feeds nothing.
    pub(crate) fn hash_dma_windows(&self, hasher: &mut crate::hash::Fnv1aHasher) {
        if self.dma_windows.is_empty() {
            return;
        }
        hasher.write(&(self.dma_windows.len() as u64).to_le_bytes());
        for w in &self.dma_windows {
            for field in [w.bus, w.device, w.bus_address, w.real, w.length] {
                hasher.write(&field.to_le_bytes());
            }
        }
    }
}
