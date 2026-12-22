//! The registers the issue model tracks, the units an instruction
//! occupies, and the [`Op`] that describes one instruction.

use super::super::erat::{Context, Invalidation};
use cellgov_ps3_abi::hw::ppu_issue as k;

/// A register the model tracks: GPRs, FPRs, VRs, the eight CR fields,
/// LR, CTR, XER and FPSCR.
pub(crate) type Reg = u8;

/// The number of registers the model tracks.
pub(crate) const REGS: usize = 108;

pub(super) const fn gpr(n: u8) -> Reg {
    n
}
const fn is_gpr(r: Reg) -> bool {
    r < 32
}
/// The cycles past its latency that register `r` takes to reach a load's
/// or store's address: [`k::PPU_ADDRESS_USE_EXTRA_CYCLES`] for a GPR,
/// and none for another register.
pub(in crate::timing) const fn address_extra(r: Reg) -> u64 {
    if is_gpr(r) {
        k::PPU_ADDRESS_USE_EXTRA_CYCLES
    } else {
        0
    }
}
pub(super) const fn fpr(n: u8) -> Reg {
    32 + n
}
pub(in crate::timing) const fn is_fpr(r: Reg) -> bool {
    r >= 32 && r < 64
}
pub(super) const fn vr(n: u8) -> Reg {
    64 + n
}
pub(in crate::timing) const fn is_vr(r: Reg) -> bool {
    r >= 64 && r < 96
}
pub(super) const fn crf(n: u8) -> Reg {
    96 + n
}
pub(super) const LR: Reg = 104;
pub(super) const CTR: Reg = 105;
pub(in crate::timing) const XER: Reg = 106;
pub(super) const FPSCR: Reg = 107;
/// An unused slot of a register list.
pub(crate) const NO_REG: Reg = u8::MAX;

/// The execution units an instruction occupies, one bit each.
pub(crate) mod unit {
    pub(crate) const FXU: u8 = 1;
    pub(crate) const LSU: u8 = 2;
    pub(crate) const BRU: u8 = 4;
    /// Vector-scalar type 1: VXU simple, complex and float, FPU
    /// arithmetic.
    pub(crate) const VSU1: u8 = 8;
    /// Vector-scalar type 2: VXU load, store and permute, FPU load and
    /// store.
    pub(crate) const VSU2: u8 = 16;
}

/// How a load's result latency is found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoadClass {
    /// A fixed-point load.
    Fixed,
    /// A floating-point load.
    Float,
    /// A vector load.
    Vector,
    /// `lwarx` or `ldarx`, which always miss the L1.
    ///
    /// [CBE-Handbook p:717 s:A.1.2] `lwarx ldarx`: forced to miss the
    /// data L1 cache.
    Reserve,
}

/// How the microcode splits a doubleword integer load across an L1 sector.
///
/// [CBE-Handbook p:730] and [CBE-Handbook p:731] Table A-5 gives the
/// microword counts of each form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoadSplit {
    /// By word, then by byte when a word half still crosses: `ld` and
    /// `ldux`.
    ///
    /// Table A-5 gives `ldux` the microword count of an `ldx`, but in the
    /// `ppu_issue_sector_cross_ldux` capture it costs what an `ld` costs.
    /// Each other load also takes this value, and the pipeline charges it
    /// by its width alone.
    Word,
    /// As [`LoadSplit::Word`], with 1 more microword: `ldx`.
    Indexed,
    /// By byte at once: `ldbrx`, which Table A-5 gives the microword
    /// count of an `ldx` split by byte.
    Byte,
    /// As [`LoadSplit::Word`], with 3 more microwords: `ldu`.
    Ldu,
}

impl LoadSplit {
    /// The cycles of a doubleword load's split across an L1 sector, when
    /// the load's first byte is at sector offset `first`.
    ///
    /// The load pays the byte retry when one of its word halves also
    /// crosses, or when the split is [`LoadSplit::Byte`].
    pub(in crate::timing) fn doubleword_cycles(self, first: u64) -> u64 {
        let indexed = match self {
            LoadSplit::Word => 0,
            LoadSplit::Indexed | LoadSplit::Byte => k::PPU_SECTOR_CROSS_INDEXED_LOAD_CYCLES,
            LoadSplit::Ldu => k::PPU_SECTOR_CROSS_LDU_CYCLES,
        };
        let retry = if self == LoadSplit::Byte || !first.is_multiple_of(4) {
            k::PPU_SECTOR_CROSS_BYTE_RETRY_CYCLES
        } else {
            0
        };
        k::PPU_SECTOR_CROSS_LOAD_CYCLES + indexed + retry
    }
}

/// How the microcode splits a store across an L1 sector.
///
/// [CBE-Handbook p:731] Table A-5 gives the microword counts of each form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StoreSplit {
    /// By word, then by byte when a word half still crosses: `std`.
    ///
    /// Each other store that no variant names also takes this value, and
    /// the pipeline charges it by its width alone. [CBE-Handbook p:731]
    /// and [CBE-Handbook p:732] Table A-5 has the PPE handle `sth` and
    /// `stw` by byte. `sthu` and `stfdu` take this value too, so the model
    /// charges each the width cost of its plain form. Table A-5 gives each
    /// more microwords than its plain form: `sthu` 7 against `sth` 5, and
    /// `stfdu` 5 against `stfd` 3.
    Word,
    /// As [`StoreSplit::Word`], with the cost of an X-form: `stdx`.
    Indexed,
    /// By byte at once, with the cost of an X-form: `stdbrx`.
    Byte,
    /// As [`StoreSplit::Word`], with 3 more microwords: `stdu`.
    Stdu,
    /// As [`StoreSplit::Word`], with a cost over the split of `stwx`:
    /// `stwu` only. [CBE-Handbook p:732] Table A-5 gives `stwu` 11
    /// microwords and `stwux` 10, but `sthu` 7, as `sthux`.
    ///
    /// The model charges the cost at issue. The pipeline also holds RA as
    /// an address for `PPU_SECTOR_CROSS_STWU_ADDRESS_CYCLES` past the end of
    /// the split. The `ppu_issue_sector_cross_stwu_follow` capture fits
    /// both, with an `addi` of another register after each `stwu`.
    Stwu,
    /// As [`StoreSplit::Word`], with a cost for each width: `stwux`,
    /// `sthux`, `stdux` and `stfdux`.
    ///
    /// The console capture of these forms times each store with a `subf`
    /// that reads the updated RA. So the cost can be the store's issue or
    /// the update's latency to the `subf`. The model charges it as issue.
    IndexedUpdate,
}

/// Where a branch takes its target from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// The instruction's own displacement.
    Direct,
    /// LR, predicted by the link stack.
    Link,
    /// CTR.
    Count,
}

/// A storage or context barrier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Barrier {
    /// A `sync` with an L field other than 1, which includes `ptesync`.
    Sync,
    /// `lwsync`: a `sync` with L = 1.
    Lwsync,
    /// `isync`.
    Isync,
}

/// The bytes of a load or store that lie on the next page, when that
/// page's real address does not follow the real address of the first
/// page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tail {
    /// The offset of the first byte on the next page. It is less than the
    /// access's length and more than zero.
    pub(crate) at: u8,
    /// The real address of the first byte on the next page.
    pub(crate) ra: u64,
}

/// What an instruction does beyond reading and writing registers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// No effect beyond its register reads and writes.
    Plain,
    /// Holds its units for this many cycles after it issues.
    Unpipelined(u16),
    /// Reads `len` bytes at effective address `ea` and real address `ra`.
    /// When `tail` is `Some`, the bytes from its offset on are at its real
    /// address. `inhibited` is true when a byte is in caching-inhibited
    /// storage. `split` is how the microcode splits the load if it
    /// crosses an L1 sector.
    Load {
        ea: u64,
        ra: u64,
        len: u8,
        class: LoadClass,
        tail: Option<Tail>,
        inhibited: bool,
        split: LoadSplit,
    },
    /// Writes `len` bytes at effective address `ea` and real address `ra`.
    /// When `tail` is `Some`, the bytes from its offset on are at its real
    /// address. A conditional store's CR field waits for the line's
    /// ownership. `inhibited` is true when a byte is in caching-inhibited
    /// storage. `split` is how the microcode splits the store if it
    /// crosses an L1 sector.
    Store {
        ea: u64,
        ra: u64,
        len: u8,
        conditional: bool,
        tail: Option<Tail>,
        inhibited: bool,
        split: StoreSplit,
    },
    /// Zeroes the line at `ra` in the L2 and drops it from the L1.
    ZeroLine { ea: u64, ra: u64 },
    /// Reloads the line at `ra` into the L2, and into the L1 set of `ea`.
    /// `ra` is `None` for a touch that the PPE cancels. `inhibited` is
    /// true when a caching-inhibited or guarded page cancels it.
    Touch {
        ea: u64,
        ra: Option<u64>,
        inhibited: bool,
    },
    /// Drops the line at `ra` from the L1 and the L2.
    Flush { ea: u64, ra: u64 },
    /// Writes the line at `ra` back and keeps it valid.
    StoreBack { ea: u64, ra: u64 },
    /// An `icbi` of effective address `ea`. The model changes no cache
    /// for it, and translates `ea` through the data ERAT.
    InstructionInvalidate { ea: u64 },
    /// An `slbie`, `slbia`, `tlbie` or `tlbiel`, which drops the data ERAT
    /// entries that it invalidates.
    EratInvalidate(Invalidation),
    /// A branch with this `BO` field.
    ///
    /// `taken` is its direction from the state it executes from. A fused
    /// pair's branch reads the CR that its compare writes.
    Branch {
        bo: u8,
        link: bool,
        target: Target,
        taken: bool,
    },
    /// Issues once every older result is ready.
    Drain,
    /// A `sync`, `lwsync` or `isync`: drains, then holds the instructions
    /// after it for the barrier's cost, which is larger while a store is
    /// still in the store queue. An `isync` then refetches.
    Barrier(Barrier),
    /// An `eieio`. It holds a later caching-inhibited load while an older
    /// one is still out (`Ncu::eieio`), and nothing else.
    Eieio,
    /// An `mtvscr`: drains, then holds its units for
    /// `PPU_MTVSCR_HOLD_CYCLES` and the younger vector-scalar
    /// instructions for `PPU_MTVSCR_YOUNGER_VSU_CYCLES`.
    VscrWrite,
    /// An `sc`. `number` is r11 before the `sc` executes, or `None`
    /// for a hypervisor call, which closes its block and charges no LV2
    /// round trip. `args` holds the low words of r3 and r4.
    Syscall { number: Option<u64>, args: [u32; 2] },
}

/// One instruction as the issue model sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Op {
    /// The units it occupies, from [`mod@unit`].
    pub(crate) units: u8,
    /// A vector permute, which may pair with a younger load or store.
    pub(crate) permute: bool,
    /// Registers read as data.
    pub(crate) srcs: [Reg; 8],
    /// Registers read as an address.
    pub(crate) addr: [Reg; 2],
    /// Registers written, each with its latency.
    pub(crate) dsts: [(Reg, u16); 3],
    /// The destinations of a load multiple or load string: the first GPR,
    /// the count and the latency. The GPRs after the first wrap from r31
    /// to r0.
    pub(crate) range: Option<(Reg, u8, u16)>,
    /// The data sources of a store multiple or store string: the first
    /// GPR, the count and the microwords before the first read. The GPRs
    /// after the first wrap from r31 to r0.
    pub(crate) src_range: Option<(Reg, u8, u8)>,
    /// What it does beyond its registers.
    pub(crate) kind: Kind,
    /// Microwords, or zero for an instruction issued whole.
    pub(crate) words: u8,
    /// Cycles a microcode sequence holds issue. Its write latencies
    /// count from its first microword.
    pub(crate) span: u8,
    /// A divide whose back-to-back runs space a sibling's dispatch groups
    /// the divide window apart: `fdiv` or `fsqrt`.
    pub(crate) spaces_sibling: bool,
    /// The context that the op's data access translates in through the
    /// data ERAT.
    pub(crate) derat: Context,
}

impl Op {
    pub(super) const fn on(units: u8) -> Self {
        Self {
            units,
            permute: false,
            srcs: [NO_REG; 8],
            addr: [NO_REG; 2],
            dsts: [(NO_REG, 0); 3],
            range: None,
            src_range: None,
            kind: Kind::Plain,
            words: 0,
            span: 0,
            spaces_sibling: false,
            derat: Context::DEFAULT,
        }
    }

    /// The effective address that the op translates through the data
    /// ERAT, or `None` when it makes no data access.
    pub(crate) fn data_ea(&self) -> Option<u64> {
        match self.kind {
            Kind::Load { ea, .. }
            | Kind::Store { ea, .. }
            | Kind::ZeroLine { ea, .. }
            | Kind::Touch { ea, .. }
            | Kind::Flush { ea, .. }
            | Kind::StoreBack { ea, .. }
            | Kind::InstructionInvalidate { ea } => Some(ea),
            _ => None,
        }
    }

    /// Replaces the real address of each storage access the op makes, and
    /// the tail of a load or store, with what `to` gives.
    ///
    /// `to` takes the effective address, the access's length and whether
    /// the access stores. A cache-line operation has a length of 1 and
    /// keeps no tail. The effective addresses stay. A cancelled touch
    /// stays cancelled.
    pub(crate) fn map_storage(&mut self, to: impl Fn(u64, u8, bool) -> (u64, Option<Tail>)) {
        match &mut self.kind {
            Kind::Load {
                ea, ra, len, tail, ..
            } => (*ra, *tail) = to(*ea, *len, false),
            Kind::Store {
                ea, ra, len, tail, ..
            } => (*ra, *tail) = to(*ea, *len, true),
            Kind::Touch {
                ea, ra: Some(ra), ..
            } => *ra = to(*ea, 1, false).0,
            Kind::Flush { ea, ra } | Kind::StoreBack { ea, ra } => {
                *ra = to(*ea, 1, false).0;
            }
            Kind::ZeroLine { ea, ra } => *ra = to(*ea, 1, true).0,
            _ => {}
        }
    }

    /// Applies what `inhibited` gives for the op's effective address and
    /// length.
    ///
    /// - A load or store takes it as its caching-inhibited flag.
    /// - A touch of a caching-inhibited byte becomes a cancelled touch. A
    ///   touch has a length of 1.
    /// - Any other op stays as it is.
    ///
    /// [CBE-Handbook p:145 s:6.1.6.2] A touch of a caching-inhibited page is cancelled, and the touch reloads no cache.
    pub(crate) fn mark_inhibited(&mut self, inhibited: impl Fn(u64, u8) -> bool) {
        match &mut self.kind {
            Kind::Load {
                ea,
                len,
                inhibited: i,
                ..
            }
            | Kind::Store {
                ea,
                len,
                inhibited: i,
                ..
            } => *i = inhibited(*ea, *len),
            Kind::Touch {
                ea,
                ra,
                inhibited: i,
            } if inhibited(*ea, 1) => (*ra, *i) = (None, true),
            _ => {}
        }
    }

    /// The effective address of the op's touch, or `None` when the op is
    /// no touch or a cancelled touch.
    pub(crate) fn touch_ea(&self) -> Option<u64> {
        match self.kind {
            Kind::Touch {
                ea, ra: Some(_), ..
            } => Some(ea),
            _ => None,
        }
    }

    /// Cancel the op's touch, so that it reloads no line. `inhibited` is
    /// true when a caching-inhibited or guarded page cancels it, and false
    /// when a fault cancels it. An op that is no touch stays as it is.
    pub(crate) fn cancel_touch(&mut self, inhibited: bool) {
        if let Kind::Touch {
            ra, inhibited: i, ..
        } = &mut self.kind
        {
            *ra = None;
            *i |= inhibited;
        }
    }

    /// Marks a divide whose back-to-back runs space a sibling's dispatch
    /// groups.
    ///
    /// The model marks `fdiv` and `fsqrt` only. The `ppu_issue_fdiv_window`
    /// and `ppu_issue_divide_window_forms` captures time the window beside
    /// back-to-back runs of these two. Back-to-back `fdivs` and `fsqrts`
    /// keep no such window. Back-to-back `divd` keep less of it in longer
    /// runs, so the model marks no fixed-point divide.
    ///
    /// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
    pub(super) fn spacing_sibling(mut self) -> Self {
        self.spaces_sibling = true;
        self
    }

    /// Reads `r` as data. A register read twice takes one slot, so
    /// `or rA,rS,rS` and `mr rA,rS` read the same set.
    pub(super) fn src(mut self, r: Reg) -> Self {
        if self.srcs.contains(&r) {
            return self;
        }
        if let Some(slot) = self.srcs.iter_mut().find(|s| **s == NO_REG) {
            *slot = r;
        }
        self
    }

    /// Reads GPR `ra` as an address unless it is the literal zero of
    /// `(RA|0)`.
    pub(super) fn base(mut self, ra: u8) -> Self {
        if ra != 0 {
            if let Some(slot) = self.addr.iter_mut().find(|s| **s == NO_REG) {
                *slot = gpr(ra);
            }
        }
        self
    }

    pub(super) fn index(mut self, rb: u8) -> Self {
        if let Some(slot) = self.addr.iter_mut().find(|s| **s == NO_REG) {
            *slot = gpr(rb);
        }
        self
    }

    pub(super) fn dst(mut self, r: Reg, lat: u64) -> Self {
        if let Some(slot) = self.dsts.iter_mut().find(|s| s.0 == NO_REG) {
            *slot = (r, lat as u16);
        }
        self
    }

    pub(super) fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    /// Sets how the microcode splits a store across an L1 sector. Any
    /// other op stays as it is.
    pub(super) fn split(mut self, how: StoreSplit) -> Self {
        if let Kind::Store { split, .. } = &mut self.kind {
            *split = how;
        }
        self
    }

    /// Sets how the microcode splits a load across an L1 sector. Any
    /// other op stays as it is.
    pub(super) fn load_split(mut self, how: LoadSplit) -> Self {
        if let Kind::Load { split, .. } = &mut self.kind {
            *split = how;
        }
        self
    }

    /// The CR0 write of an `Rc = 1` form the decoder issues whole.
    pub(super) fn record_cr0(self, rc: bool) -> Self {
        if rc {
            self.dst(crf(0), k::PPU_COMPARE_LATENCY_CYCLES)
        } else {
            self
        }
    }

    /// A microcode sequence of `words` microwords that holds issue for
    /// `span` cycles.
    pub(super) fn microcode(mut self, words: u8, span: u8) -> Self {
        self.words = words;
        self.span = span;
        self
    }

    /// The microcoded `Rc = 1` form of an operation of latency `lat`:
    /// the base operation, then a compare that waits for it.
    ///
    /// [CBE-Handbook p:726 s:A.1.3.1] a CR-recording instruction is the
    /// base operation followed by a dependent compare.
    pub(super) fn cr_recording(self, rt: Reg, lat: u64) -> Self {
        let span = lat + k::PPU_COMPARE_LATENCY_CYCLES;
        self.dst(rt, lat).dst(crf(0), span).microcode(2, span as u8)
    }

    /// A shift or rotate by a register: `mt_shr`, two no-ops, then the
    /// root instruction, and with `Rc = 1` a compare after it.
    ///
    /// [CBE-Handbook p:728 s:A.1.3.1] indirect shifts and rotates: 4
    /// microwords, 5 when recording.
    pub(super) fn indirect_shift(self, ra: Reg, rc: bool) -> Self {
        let root = 3 + k::PPU_FX_LATENCY_CYCLES;
        if rc {
            let span = root + k::PPU_COMPARE_LATENCY_CYCLES;
            self.dst(ra, root)
                .dst(crf(0), span)
                .microcode(5, span as u8)
        } else {
            self.dst(ra, root).microcode(4, 4)
        }
    }

    /// The GPRs a load multiple or load string writes.
    pub(crate) fn range_targets(&self) -> impl Iterator<Item = Reg> {
        self.range
            .into_iter()
            .flat_map(|(first, n, _)| gpr_run(first, n))
    }

    /// The registers this one writes.
    pub(crate) fn writes(&self) -> impl Iterator<Item = Reg> + '_ {
        self.dsts
            .iter()
            .map(|d| d.0)
            .filter(|r| *r != NO_REG)
            .chain(self.range_targets())
    }

    /// Whether this one is a pipelined fixed-point instruction issued
    /// whole, whose writes land in issue order.
    pub(crate) fn writes_in_order(&self) -> bool {
        self.units == unit::FXU && self.words == 0 && self.kind == Kind::Plain
    }

    /// The registers this one reads as data, each with the cycles after
    /// issue it reads that register.
    ///
    /// A store multiple or store string reads its `i`th source `lead + i`
    /// cycles after issue. Its first `lead` microwords read no source, and
    /// each later microword reads one word.
    ///
    /// [CBE-Handbook p:729 s:A.1.3.1] `lmw stmw`: 2 + 1 x words microwords.
    pub(crate) fn reads(&self) -> impl Iterator<Item = (Reg, u64)> + '_ {
        let run = self
            .src_range
            .into_iter()
            .flat_map(|(first, n, lead)| gpr_run(first, n).zip(u64::from(lead)..));
        self.srcs
            .iter()
            .filter(|r| **r != NO_REG)
            .map(|&r| (r, 0))
            .chain(run)
    }

    /// Whether this one is an `mfvscr`, the one drain that writes a VR.
    pub(crate) fn is_vscr_read(&self) -> bool {
        self.kind == Kind::Drain && self.writes().any(is_vr)
    }

    /// Whether this one is an `mffs`, the one drain that writes an FPR.
    pub(crate) fn is_fpscr_read(&self) -> bool {
        self.kind == Kind::Drain && self.writes().any(is_fpr)
    }

    /// Whether this one reads a register `other` writes.
    pub(crate) fn reads_any_of(&self, other: &Op) -> bool {
        other
            .writes()
            .any(|w| self.reads().any(|(r, _)| r == w) || self.addr.contains(&w))
    }
}

/// `n` GPRs from `first` up, with r0 after r31.
///
/// [PPC-Book1 p:48 s:3.3.6] a load string's target register advances as
/// `r + 1 (mod 32)`.
fn gpr_run(first: Reg, n: u8) -> impl Iterator<Item = Reg> {
    (0..n.min(32)).map(move |i| (first + i) % 32)
}
