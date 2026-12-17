//! The order of a thread's caching-inhibited loads and stores at the
//! noncacheable unit (NCU) and on the I/O interface.
//!
//! [CBE-Handbook p:134 s:6.1.2.2] The CIU sends an access to the NCU or to the L2 by the page's I bit.
//!
//! [CBE-Handbook p:560 s:20.1.2.5] The PPE has one caching-inhibited load outstanding at a time, and issues no new one until the older load's data returns.
//!
//! [CBE-Handbook p:189 s:7.7.2.1] Read and write commands to an IOIF go out on it in the order they are performed on the EIB.
//!
//! The captures time accesses to RSX local memory in a pass of an L1-hit
//! chain. libgcm maps that memory caching-inhibited. The captures show:
//! - `ppu_issue_inhibited_store_pending`: a load after a store and 32
//!   independent `addi` costs 524 and 555 more in two runs than the load
//!   alone, but a store held behind an outstanding load adds only 151 to
//!   a `sync` after it;
//! - `ppu_issue_inhibited_store_order`: an `eieio` between a load and a
//!   store takes the store's cost away;
//! - `ppu_issue_inhibited_store_gap`: the store's cost does not change
//!   with 0 to 512 independent `addi` between the load and the store.
//!
//! So a load that reaches the bus after a store waits for the device to
//! perform the store. A store held behind an outstanding load goes when
//! the load's data returns. A next load released at the same cycle goes
//! first. A next load that reloads its data ERAT translation after the
//! wait goes after the store.

use cellgov_ps3_abi::hw::ppu_issue as k;

/// One thread's caching-inhibited accesses, as the NCU orders them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Ncu {
    /// The cycle the data of the last caching-inhibited load returns, or
    /// 0 before any such load.
    data: u64,
    /// The first cycle the next caching-inhibited load can leave the
    /// thread: `data`, or later after an `eieio`.
    release: u64,
    /// The first cycle the next caching-inhibited load can issue, past a
    /// store held behind the last load.
    free: u64,
    /// The cycle the last caching-inhibited store went to the bus, or
    /// `None` before any such store. A store can go at cycle 0.
    store: Option<u64>,
    /// Whether that store waited behind a load until its release.
    held: bool,
    /// Whether an `eieio` came between the load that held that store and
    /// the store. An `eieio` after the store leaves this false.
    fenced: bool,
}

impl Ncu {
    /// Records `data` as the cycle the last caching-inhibited load's data
    /// returns.
    pub(crate) fn load(&mut self, data: u64) {
        self.data = data;
        self.release = data;
        self.free = data;
    }

    /// Records a caching-inhibited store issued at cycle `t`.
    ///
    /// A store issued while a load is out goes when the next load is
    /// released. Without an `eieio` between them, it holds that load
    /// [`k::PPU_STORE_DRAIN_CYCLES`] more. In the
    /// `ppu_issue_derat_inhibited` capture such a store adds 29 cycles to
    /// a pass when the data ERAT holds both blocks.
    pub(crate) fn store(&mut self, t: u64) {
        self.held = self.data > t;
        self.fenced = self.held && self.release != self.data;
        if self.held {
            self.store = Some(self.release);
            if !self.fenced {
                self.free = self.free.max(self.data + k::PPU_STORE_DRAIN_CYCLES);
            }
        } else {
            self.store = Some(t);
        }
    }

    /// Delays by `stalled` each of the NCU's cycles later than `began`,
    /// for a sibling's stall from `began`.
    ///
    /// The load's data time here is the one its targets are ready at, and
    /// a sibling's stall delays those. So its release, the next load's
    /// first cycle and a store held until that release move with it.
    pub(crate) fn stretch(&mut self, began: u64, stalled: u64) {
        let store = self.store.as_mut();
        for time in [
            Some(&mut self.data),
            Some(&mut self.release),
            Some(&mut self.free),
            store,
        ]
        .into_iter()
        .flatten()
        {
            if *time > began {
                *time += stalled;
            }
        }
    }

    /// The first cycle a `sync` can start for the caching-inhibited
    /// stores: [`k::PPU_INHIBITED_STORE_DONE_CYCLES`] after the last one
    /// went to the bus, or 0 before any.
    ///
    /// [CBE-Handbook p:795 s:C.3.5] A `sync` at the bottom of the store queue waits for the BIU's `st_done` signal.
    pub(crate) fn store_done(&self) -> u64 {
        self.store
            .map_or(0, |store| store + k::PPU_INHIBITED_STORE_DONE_CYCLES)
    }

    /// Records an `eieio` issued at cycle `t`. While a load is out, the
    /// next caching-inhibited load leaves no earlier than
    /// [`k::PPU_INHIBITED_EIEIO_CYCLES`] after the load's data returns.
    pub(crate) fn eieio(&mut self, t: u64) {
        if self.data > t {
            self.release = self.release.max(self.data + k::PPU_INHIBITED_EIEIO_CYCLES);
            self.free = self.free.max(self.release);
        }
    }

    /// The cycle a caching-inhibited load that reaches the thread at
    /// cycle `t` issues. `erat` is its data ERAT reload.
    ///
    /// A load can reach the thread before the last load's data, with its
    /// translation reload ending after that data. The load then waits for
    /// its release and reloads its translation after the data returns.
    ///
    /// The load reaches the bus after the last store. It waits
    /// [`k::PPU_INHIBITED_STORE_LOAD_CYCLES`] after that store in two
    /// cases:
    /// - the store went when it issued, before this load;
    /// - the store waited behind the last load, no `eieio` came between
    ///   them, and this load reloads its translation.
    ///
    /// A load released with a held store and no reload goes first.
    ///
    /// An `eieio` after the held store keeps the second case, because the
    /// `eieio` orders the store before this load.
    ///
    /// [CBE-Handbook p:560] Table 20-4 has an `eieio` order a store to device memory before a later load.
    pub(crate) fn issue(&self, t: u64, erat: u64) -> u64 {
        let waits = self.data != 0 && self.data + erat > t;
        let released = if waits {
            t.max(self.release).max(self.data + erat)
        } else {
            t
        };
        let issue = released.max(self.free);
        let Some(store) = self.store else {
            return issue;
        };
        let behind = if self.held && waits {
            erat != 0 && !self.fenced
        } else {
            released > store
        };
        if behind {
            issue.max(store + k::PPU_INHIBITED_STORE_LOAD_CYCLES)
        } else {
            issue
        }
    }
}

#[cfg(test)]
#[path = "tests/ncu_tests.rs"]
mod tests;
