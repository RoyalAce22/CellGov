//! The cycle the NCU lets a caching-inhibited load issue, after the
//! accesses before it, and how a sibling's stall moves the NCU's cycles.

use super::Ncu;
use crate::timing::cache::Caches;
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The cycle the first load's data returns.
const DATA: u64 = 1000;

/// A data ERAT reload.
const RELOAD: u64 = k::PPU_DERAT_MISS_CYCLES;

/// A reload that ends after the release an `eieio` gives a load.
const LONG_RELOAD: u64 = 200;

/// The store before the load, and what comes before it.
#[derive(Clone, Copy, Debug)]
enum Store {
    /// A load still out, then a store at the cycle its data returns.
    AtData,
    /// A load still out, then an `eieio` at the cycle its data returns.
    EieioAtData,
    /// A store issued at cycle 0, with no load before it.
    First,
    /// No load and no store.
    Fresh,
    /// A load still out, then a store behind it.
    Held,
    /// A load still out, an `eieio`, then a store behind it.
    Fenced,
    /// A load still out, a store behind it, then an `eieio`.
    HeldFenced,
    /// A store issued at [`DATA`] + 1000, with no load out.
    Idle,
    /// A load still out, and no store.
    LoadOnly,
}

/// One case: its name, the store before the load, the cycle the load reaches
/// the thread, its ERAT reload, and the cycle it issues.
type Row = (&'static str, Store, u64, u64, u64);

/// Sort the rows by name.
const ROWS: [Row; 16] = [
    (
        "a load after a store as the last load's data returns waits for no store",
        Store::AtData,
        500,
        0,
        DATA,
    ),
    (
        "a load after a store at cycle 0 waits for it",
        Store::First,
        20,
        0,
        k::PPU_INHIBITED_STORE_LOAD_CYCLES,
    ),
    (
        "a load after an eieio as the last load's data returns goes with the data",
        Store::EieioAtData,
        500,
        0,
        DATA,
    ),
    (
        "a load after an eieio goes with the store",
        Store::Fenced,
        500,
        RELOAD,
        DATA + k::PPU_INHIBITED_EIEIO_CYCLES,
    ),
    (
        "a load after an eieio, reaching the thread past its data, goes when the eieio lets it",
        Store::Fenced,
        DATA + 50,
        0,
        DATA + k::PPU_INHIBITED_EIEIO_CYCLES,
    ),
    (
        "a load after an idle store waits for it",
        Store::Idle,
        DATA + 1020,
        0,
        DATA + 1000 + k::PPU_INHIBITED_STORE_LOAD_CYCLES,
    ),
    (
        "a load long after an idle store waits for nothing",
        Store::Idle,
        DATA + 5000,
        0,
        DATA + 5000,
    ),
    (
        "a load past the data of the load before a held store waits for the store",
        Store::Held,
        DATA + 500,
        0,
        DATA + k::PPU_INHIBITED_STORE_LOAD_CYCLES,
    ),
    (
        "a load reaching the thread as its reload ends, past an eieio's release, waits for the held store",
        Store::Fenced,
        DATA + LONG_RELOAD,
        LONG_RELOAD,
        DATA + k::PPU_INHIBITED_EIEIO_CYCLES + k::PPU_INHIBITED_STORE_LOAD_CYCLES,
    ),
    (
        "a load that reloads its translation after a held store and an eieio waits for the store",
        Store::HeldFenced,
        500,
        RELOAD,
        DATA + k::PPU_INHIBITED_STORE_LOAD_CYCLES,
    ),
    (
        "a load that reloads its translation after a load waits for its data",
        Store::LoadOnly,
        500,
        RELOAD,
        DATA + RELOAD,
    ),
    (
        "a load that reloads its translation after an idle store waits for it",
        Store::Idle,
        DATA + 1020,
        RELOAD,
        DATA + 1000 + k::PPU_INHIBITED_STORE_LOAD_CYCLES,
    ),
    (
        "a load that reloads its translation comes after the held store",
        Store::Held,
        500,
        RELOAD,
        DATA + k::PPU_INHIBITED_STORE_LOAD_CYCLES,
    ),
    (
        "a load that reloads its translation long after a load waits for nothing",
        Store::LoadOnly,
        DATA + 500,
        RELOAD,
        DATA + 500,
    ),
    (
        "a load with no load before it and a translation reload goes at once",
        Store::Fresh,
        0,
        RELOAD,
        0,
    ),
    (
        "a load with no reload goes before the held store, past the drain",
        Store::Held,
        500,
        0,
        DATA + k::PPU_STORE_DRAIN_CYCLES,
    ),
];

#[test]
fn each_caching_inhibited_load_issues_when_the_ncu_lets_it_go() {
    for (name, store, t, erat, issue) in ROWS {
        let mut ncu = Ncu::default();
        if !matches!(store, Store::First | Store::Fresh) {
            ncu.load(DATA);
        }
        match store {
            Store::AtData => ncu.store(DATA),
            Store::EieioAtData => ncu.eieio(DATA),
            Store::First => ncu.store(0),
            Store::Fresh => {}
            Store::Held => ncu.store(10),
            Store::Fenced => {
                ncu.eieio(5);
                ncu.store(10);
            }
            Store::HeldFenced => {
                ncu.store(10);
                ncu.eieio(15);
            }
            Store::Idle => ncu.store(DATA + 1000),
            Store::LoadOnly => {}
        }
        assert_eq!(ncu.issue(t, erat), issue, "{name}");
    }
}

/// `STORE` is the cycle an idle store before the load issues. `STALLED`
/// is the length of a sibling's stall.
const STORE: u64 = 100;
const STALLED: u64 = 100;

/// One case of a sibling's stall: its name, the stall's start, and the
/// issue cycle of a load that reaches the thread at cycle 0 with no
/// reload and of a `sync` after the store.
type StretchRow = (&'static str, u64, (u64, u64));

/// Sort the rows by name.
const STRETCH_ROWS: [StretchRow; 3] = [
    (
        "a stall from before the store moves the store and the load's data",
        STORE - 1,
        (
            DATA + STALLED,
            STORE + STALLED + k::PPU_INHIBITED_STORE_DONE_CYCLES,
        ),
    ),
    (
        "a stall from the load's data moves nothing",
        DATA,
        (DATA, STORE + k::PPU_INHIBITED_STORE_DONE_CYCLES),
    ),
    (
        "a stall from the store moves only the load's data",
        STORE,
        (DATA + STALLED, STORE + k::PPU_INHIBITED_STORE_DONE_CYCLES),
    ),
];

#[test]
fn a_siblings_stall_delays_only_the_ncu_cycles_later_than_its_start() {
    for (name, began, (load, sync)) in STRETCH_ROWS {
        let mut caches = Caches::new();
        caches.ncu.store(STORE);
        caches.ncu.load(DATA);
        caches.stretch_touches(began, STALLED);
        let ncu = caches.ncu;
        assert_eq!((ncu.issue(0, 0), ncu.store_done()), (load, sync), "{name}");
    }
}
