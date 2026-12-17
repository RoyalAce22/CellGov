//! The issue model's loads: the wait for the data ERAT, the cache level
//! of each line, the split across an L1 sector and the cycles the
//! targets are ready.

use super::store_queue::{bytes_in, claim_rc_machine, reload_free_for};
use super::{L2TaskKind, PpeTiming, Queued, Tables};
use crate::timing::cache::{Caches, Level, Operand};
use crate::timing::op::{unit, Kind, LoadClass, LoadSplit, Op, NO_REG};
use cellgov_ps3_abi::hw::ppu_issue as k;

impl PpeTiming {
    /// The cycles that a load or store of the bytes of `at`, issued at
    /// cycle `t`, waits for the data ERAT. The instructions after it issue
    /// no earlier than `t` plus that wait.
    ///
    /// [CBE-Handbook p:82 s:4.2.4.2] A load or store that misses the ERAT flushes all later instructions while the ERAT reloads the translation.
    ///
    /// A cacheable access waits the cycles that
    /// [`Caches::access_translation`] gives. A caching-inhibited store
    /// waits the cycles that [`Caches::block_translation`] gives for its
    /// first byte. A caching-inhibited load does not call this function:
    /// [`Self::load`] uses [`Caches::inhibited_load_translation`].
    pub(super) fn translate(&mut self, t: u64, at: Operand, inhibited: bool) -> u64 {
        let wait = if inhibited {
            self.tables.caches.block_translation(at.ea)
        } else {
            self.tables.caches.access_translation(at)
        };
        self.hold_translation(t, wait)
    }

    /// The cycles that a `dcbz`, `dcbf`, `dcbst` or `icbi` of effective
    /// address `ea`, issued at cycle `t`, waits for the data ERAT. The
    /// instructions after it issue no earlier than `t` plus that wait.
    ///
    /// The wait is [`Caches::block_translation`]'s.
    pub(super) fn translate_block(&mut self, t: u64, ea: u64) -> u64 {
        let wait = self.tables.caches.block_translation(ea);
        self.hold_translation(t, wait)
    }

    /// Holds the instructions after an access issued at cycle `t` until
    /// `t` plus `wait`, the access's wait for the data ERAT, and returns
    /// `wait`.
    fn hold_translation(&mut self, t: u64, wait: u64) -> u64 {
        let c = &mut self.core;
        if wait != 0 && t + wait > c.floor {
            c.floor = t + wait;
            c.older = None;
        }
        wait
    }

    /// Sets the ready cycles of a load's targets from:
    /// - the level where the load found its line;
    /// - the cycle the last touch took its request
    ///   ([`k::PPU_TOUCH_ISSUE_INTERVAL_CYCLES`]), and the wait a run of
    ///   touches past a full touch queue leaves the first load after it
    ///   ([`Caches::touch_wait`]);
    /// - a touch of the line still on its way;
    /// - the reloads that the L1 set of a missed line holds;
    /// - the read-and-claim machine of the L2 that a miss to memory takes;
    /// - a flush or store-back still busy with the line;
    /// - a store to the same bytes still in the store queue.
    ///
    /// A load that waits for such a store also holds the issue of the
    /// instructions after it. The store queue and the sector check use
    /// the real address.
    ///
    /// A miss to memory keeps a read-and-claim machine for
    /// [`k::PPU_LOAD_MISS_RC_CYCLES`] from its start ([`load_lines`]).
    ///
    /// When `inhibited` is true, the load reads no cache and changes no
    /// tag. The documents do not give the trip of a caching-inhibited
    /// load. CellGov charges it the trip the console captures show,
    /// [`k::PPU_INHIBITED_LOAD_USE_CYCLES`].
    ///
    /// A caching-inhibited load also waits for the last line that a touch
    /// brings. In the `ppu_issue_touch_inhibited_count` capture, a load of
    /// RSX local memory costs 489 to 523 cycles more after 1, 2 or 4
    /// touches of memory lines. After 8 touches and 200 independent
    /// instructions it costs 727 more. In the
    /// `ppu_issue_touch_inhibited_wait` capture, it costs 940 more after 8
    /// touches. A cacheable load of a line in another set waits for none of
    /// their lines, only for the last touch to take its request.
    ///
    /// [CBE-Handbook p:134 s:6.1.2.2] The CIU sends an access to the NCU or to the L2 by the page's I bit.
    /// [CBE-Handbook p:208 s:8.4.1.1] A caching-inhibited load is an EIB operation of the instruction's own length.
    ///
    /// The load reads the caches at its issue cycle `t`. Its targets are
    /// ready no earlier than the latency of the level it found its line
    /// in after `exec`, the cycle the VSU issue queue lets the op go.
    ///
    /// [CBE-Handbook p:757 s:A.6.2] A VXU or FPU load goes to the LSU for the L1 at issue, and its data waits in a load target buffer until the VSU issue queue issues the load.
    ///
    /// The `ppu_issue_vscr_miss` capture shows that a miss does not hide
    /// the queue's wait. An `mtvscr` before an `lfd` or `lvx` in a pointer
    /// chase adds 55 to 58 cycles an iteration when each load misses the
    /// L2, and 59 to 60 when each load hits the L1.
    ///
    /// A cacheable load that misses the data ERAT ([`Self::translate`])
    /// starts that many cycles later when the L1 or the L2 holds its line.
    /// A cacheable load that misses the L2 starts on time, and its trip
    /// holds the ERAT miss:
    /// - [`k::PPU_MEMORY_LOAD_ERAT_MISS_CYCLES`] when the ERAT misses;
    /// - [`k::PPU_MEMORY_LOAD_ERAT_HIT_CYCLES`] when the ERAT holds the
    ///   load's block.
    ///
    /// [`k::PPU_DERAT_MISS_CYCLES`] gives the evidence.
    ///
    /// A caching-inhibited load takes [`k::PPU_INHIBITED_LOAD_USE_CYCLES`].
    /// It issues when the NCU lets it go ([`Ncu::issue`]).
    ///
    /// [`Ncu::issue`]: crate::timing::ncu::Ncu::issue
    pub(super) fn load(
        &mut self,
        t: u64,
        exec: u64,
        op: &Op,
        at: Operand,
        class: LoadClass,
        inhibited: bool,
    ) {
        let erat = if inhibited {
            let wait = self.tables.caches.inhibited_load_translation(at.ea);
            self.hold_translation(t, wait)
        } else {
            self.translate(t, at, false)
        };
        let memory_trip = if inhibited {
            k::PPU_INHIBITED_LOAD_USE_CYCLES
        } else if erat == 0 {
            k::PPU_MEMORY_LOAD_ERAT_HIT_CYCLES
        } else {
            k::PPU_MEMORY_LOAD_ERAT_MISS_CYCLES
        };
        let tables = &mut *self.tables;
        // The load starts when its L1 set can take its reload, and when a
        // flush or store-back still busy with its lines finishes.
        let busy = tables.caches.busy(t, at);
        let (level, queued) = if inhibited {
            (Level::Memory, 0)
        } else {
            let reserve = class == LoadClass::Reserve;
            load_lines(tables, t, at, reserve, busy, memory_trip)
        };
        let arrival = match level {
            Level::Memory => 0,
            Level::L1 | Level::L2 => tables.caches.arrival(t, at),
        };
        let (t, exec) = match level {
            Level::Memory => (t, exec),
            Level::L1 | Level::L2 => (t + erat, exec + erat),
        };
        let start = t.max(queued).max(busy).max(tables.caches.touch_wait(t));
        let start = if inhibited {
            let issue = tables.caches.ncu.issue(t, erat);
            start.max(tables.caches.touch_arrived()).max(issue)
        } else {
            start
        };
        let Operand { ra, len, .. } = at;
        let hit_lat = match class {
            LoadClass::Fixed | LoadClass::Reserve => k::PPU_LOAD_FX_USE_CYCLES,
            LoadClass::Float => k::PPU_FP_LOAD_LATENCY_CYCLES,
            LoadClass::Vector => k::PPU_VMX_LOAD_LATENCY_CYCLES,
        };
        let miss_lat = match level {
            Level::L1 => None,
            Level::L2 => Some(k::PPU_L2_LOAD_USE_CYCLES),
            Level::Memory => Some(memory_trip),
        };
        let end = ra.wrapping_add(u64::from(len.max(1)));
        let forwarded = recycle_cycle(&tables.stores, t, op, ra, end);
        let c = &mut self.core;
        // The recycled load holds the instructions after it until the
        // store writes the cache, and gets its data later.
        if let Some(f) = forwarded {
            let release = f - (k::PPU_LOAD_HIT_STORE_CYCLES - k::PPU_LOAD_HIT_STORE_RELEASE_CYCLES);
            if release > c.floor {
                c.floor = release;
                c.older = None;
            }
        }
        // [CBE-Handbook p:730 s:A.1.3.2] an integer load across a 32-byte
        // sector is flushed, refetched and split into microcode, so the
        // instructions after it issue again behind it.
        //
        // The flush comes after the load's wait for its L1 set. In the
        // `ppu_issue_touch_set_split` capture the sector costs a load
        // behind 2 touches of its set 85 cycles more than it costs one
        // that waits for no set. That load misses the L1, so the hold past
        // its data below comes later than this floor and carries the wait.
        let split = sector_split_cycles(op, ra, len, class);
        if split != 0 && start + split > c.floor {
            c.floor = start + split;
            c.older = None;
        }
        let micro = u64::from(op.span) + split;
        let targets = op
            .dsts
            .iter()
            .map(|d| d.0)
            .filter(|r| *r != NO_REG && !is_update_target(op, *r))
            .chain(op.range_targets());
        let (data, addr) = match miss_lat {
            None => {
                let addr = if class == LoadClass::Fixed {
                    k::PPU_L1_LOAD_USE_CYCLES
                } else {
                    hit_lat
                };
                (start + micro + hit_lat, start + micro + addr)
            }
            Some(lat) => (start + micro + lat, start + micro + lat),
        };
        // The load can find a touched line in the cache before the line
        // arrives from memory. The load then waits for the line, but no
        // longer than its own trip to memory, `memory_trip`. That trip
        // starts no earlier than the touch's request when the touch waited
        // for its L1 set.
        //
        // In a chase through memory in line order, the ERAT holds the
        // load's block. There a touch and then a load of its line take
        // 420.2 cycles per load in the `ppu_issue_touch_reload` capture, and
        // 420.5 in `ppu_issue_touch_again`, about the trip of
        // `k::PPU_MEMORY_LOAD_ERAT_HIT_CYCLES`.
        //
        // [CBE-Handbook p:146 s:6.1.6.2] by default, data prefetch has the
        // lowest priority of any queue in the load subunit.
        let arrival = arrival.min(start + micro + memory_trip);
        let waits = arrival > data;
        let (data, addr) = (data.max(arrival), addr.max(arrival));
        let (data, addr) = match forwarded {
            Some(f) => (data.max(f), addr.max(f)),
            None => (data, addr),
        };
        let (data, addr) = if exec > t {
            let queued_data = exec + micro + miss_lat.unwrap_or(hit_lat);
            (data.max(queued_data), addr.max(queued_data))
        } else {
            (data, addr)
        };
        if inhibited {
            self.tables.caches.ncu.load(data);
        }
        // The microcode merges the parts of a split load that misses the
        // L1 only when its data arrives. So the instructions after it wait
        // for that data and for their refetch. In the
        // `ppu_issue_load_cross_machines` capture, independent `ld` that
        // each cross into a second line the L2 does not hold take one
        // trip to memory each.
        //
        // A load of a line that a touch has in flight waits for the line
        // and holds the instructions after it the same way, and so does a
        // load that a store forwards to. In the `ppu_issue_load_cross_hold` capture the first costs
        // the sector 336 cycles an iteration in a loop of 128 `addi` after
        // a touch of a memory line, and the model gives 320. A forwarded
        // load costs 202 to 216, and the model gives 93.
        let held = data + k::PPU_SECTOR_CROSS_MISS_REFETCH_CYCLES;
        if split != 0 && (miss_lat.is_some() || waits) && held > c.floor {
            c.floor = held;
            c.older = None;
        }
        for r in targets {
            c.ready[r as usize] = data;
            c.addr_ready[r as usize] = addr;
            if miss_lat.is_some() || waits {
                c.miss[r as usize] = data;
            }
        }
    }
}

/// Whether `r` is the address register a load with update writes, which
/// the FXU produces apart from the load's data.
///
/// The instruction updates only RA, the first address register. An
/// indexed form may load into its RB, and that target still waits for
/// the load.
///
/// [PPC-Book1 p:37 s:3.3.2] `lwzux` is an invalid form only for `RA = 0`
/// or `RA = RT`, so `RT = RB` is valid.
fn is_update_target(op: &Op, r: u8) -> bool {
    op.units & unit::FXU != 0 && op.addr[0] == r && op.words == 0
}

/// The cycle a store still in the store queue lets the load of the bytes
/// `[ra, end)`, issued at cycle `t`, recycle, or `None` when no store the
/// load overlaps is still pending.
///
/// [CBE-Handbook p:762 s:A.7.4] A load that hits a store still in the store queue waits until the store has written its data into the cache, and is then recycled.
///
/// The same note says the PPU recycles the load after all older
/// stores complete. The load waits only for the entries it overlaps:
/// - In the `ppu_issue_multiple` capture an `lwz` of the first word
///   of an 8-word `stmw` takes 71 cycles an iteration. A wait for
///   the second entry too gives 100.
/// - In the `ppu_issue_load_hit_store` capture three stores to
///   other lines before or after the store to the loaded line add
///   at most 3 cycles to a 46-cycle chain.
/// - In the `ppu_issue_store_gather_hit` capture a load of bytes in
///   a stored 16-byte block that no store wrote takes 8 cycles an
///   iteration, as a load of a line no store writes does.
fn recycle_cycle(stores: &[Queued], t: u64, op: &Op, ra: u64, end: u64) -> Option<u64> {
    stores
        .iter()
        .filter(|s| s.mask & bytes_in(s.block, ra, end) != 0)
        .map(|s| s.done)
        .filter(|done| *done > t)
        .max()
        .map(|done| {
            // A recycled microcoded load runs its microcode again.
            if op.words == 0 {
                done
            } else {
                done + k::PPU_MICROCODE_ROM_CYCLES + u64::from(op.span)
            }
        })
}

/// A cacheable load at cycle `t` of the bytes of `at`, read line by line.
/// It returns:
/// - the level of the farthest line it reads;
/// - the first cycle its L1 misses can go to the L2, or 0.
///
/// Each line the L2 does not hold waits for a read-and-claim machine in
/// its own L2 congruence class, and for each fetch for a store that
/// started by the cycle a machine can take it ([`reload_free_for`]). An
/// older store's fetch that starts later holds no load. The load then
/// takes that machine from the later of its own start and `busy`, the
/// cycle a flush or store-back of the load's lines finishes. So a load
/// across two such lines takes two machines, and a first line the L2
/// holds takes none.
///
/// The `ppu_issue_load_cross_class` capture shows each wait. A load of a
/// line in the class of either line of an `ld` across two missing lines
/// makes the `sync` after them wait for a second fetch. With the first
/// line in the L2, only a load in the second line's class does.
///
/// [CBE-Handbook p:140 s:6.1.5.1] Each entry of the L2's read-and-claim queue holds one 128-byte cache line.
fn load_lines(
    tables: &mut Tables,
    t: u64,
    at: Operand,
    skip_l1: bool,
    busy: u64,
    memory_trip: u64,
) -> (Level, u64) {
    let (mut level, mut queued) = (Level::L1, 0);
    for line in Caches::load_lines(at) {
        let ra = line.address();
        let machine_free = reload_free_for(tables, t, ra, L2TaskKind::Reload);
        let (got, goes) = tables
            .caches
            .load_line(t, line, skip_l1, machine_free, memory_trip);
        if got == Level::Memory {
            let start = t.max(goes).max(busy);
            claim_rc_machine(
                tables,
                start,
                ra,
                k::PPU_LOAD_MISS_RC_CYCLES,
                L2TaskKind::Reload,
            );
        }
        level = level.max(got);
        queued = queued.max(goes);
    }
    (level, queued)
}

/// The cycles of an integer load's split across an L1 sector, or 0.
///
/// A load multiple, and a load whose bytes stay inside one sector, cost 0.
/// A doubleword pays what [`LoadSplit::doubleword_cycles`] gives.
///
/// [CBE-Handbook p:730 s:A.1.3.2] a misaligned integer load that stays
/// inside one 32-byte sector performs as an aligned one.
fn sector_split_cycles(op: &Op, ea: u64, len: u8, class: LoadClass) -> u64 {
    let first = ea % k::PPU_L1_SECTOR_BYTES;
    if class != LoadClass::Fixed
        || op.words != 0
        || first + u64::from(len) <= k::PPU_L1_SECTOR_BYTES
    {
        return 0;
    }
    let split = match op.kind {
        Kind::Load { split, .. } => split,
        _ => LoadSplit::Word,
    };
    match len {
        4 => k::PPU_SECTOR_CROSS_WORD_LOAD_CYCLES,
        2 => k::PPU_SECTOR_CROSS_HALFWORD_LOAD_CYCLES,
        _ => split.doubleword_cycles(first),
    }
}
