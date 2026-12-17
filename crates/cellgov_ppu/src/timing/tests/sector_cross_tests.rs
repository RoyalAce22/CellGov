//! What the issue model charges a load or a store whose bytes reach the
//! next L1 sector.

use super::{classify, PpeTiming};
use crate::instruction::{FusedPair, PpuInstruction as I};
use crate::state::PpuState;
use cellgov_ps3_abi::hw::ppu_issue as k;

/// The start of a line the loads read.
const LINE: u64 = 0x10_0000;

/// The cycles from `load` to an `addi` that uses its result in r4.
///
/// `load` reads from r3 = [`LINE`]. A load of the line's first word runs
/// first and leaves the line in the L1.
fn use_gap(load: I) -> u64 {
    use_gap_with(load, 0)
}

/// [`use_gap`] with r7 = `r7`.
fn use_gap_with(load: I, r7: u64) -> u64 {
    use_gap_at(load, LINE, r7)
}

/// [`use_gap_with`] with r3 = `r3`.
fn use_gap_at(load: I, r3: u64, r7: u64) -> u64 {
    let mut state = PpuState::new();
    state.set_gpr(3, r3);
    state.set_gpr(7, r7);
    let warm = I::Lwz {
        rt: 6,
        ra: 3,
        imm: 0,
    };
    let uses = I::Addi {
        rt: 5,
        ra: 4,
        imm: 1,
    };
    let mut timing = PpeTiming::new();
    let mut cycles = Vec::new();
    for (i, insn) in [warm, load, uses].iter().enumerate() {
        let at = 0x1000 + 4 * i as u64;
        let (ops, n) = classify(insn, &state);
        let issued = timing.retire_instruction(at, &ops[..n], at + 4 * n.max(1) as u64);
        cycles.push(issued[0]);
    }
    cycles[2] - cycles[1]
}

const fn ld(imm: i16) -> I {
    I::Ld { rt: 4, ra: 3, imm }
}

const fn lwz(imm: i16) -> I {
    I::Lwz { rt: 4, ra: 3, imm }
}

#[test]
fn a_load_that_ends_at_a_sector_end_costs_what_an_aligned_load_costs() {
    let aligned = use_gap(ld(16));
    assert_eq!(use_gap(ld(24)), aligned, "ld of bytes 24 to 31");
    assert_eq!(use_gap(lwz(28)), use_gap(lwz(16)), "lwz of bytes 28 to 31");
}

const fn ldx() -> I {
    I::Ldx {
        rt: 4,
        ra: 3,
        rb: 7,
    }
}

const fn lhz(imm: i16) -> I {
    I::Lhz { rt: 4, ra: 3, imm }
}

#[test]
fn an_integer_load_across_a_sector_pays_the_split_of_its_width() {
    assert_eq!(
        use_gap(ld(28)),
        use_gap(ld(16)) + k::PPU_SECTOR_CROSS_LOAD_CYCLES,
        "ld of bytes 28 to 35",
    );
    assert_eq!(
        use_gap(lwz(30)),
        use_gap(lwz(16)) + k::PPU_SECTOR_CROSS_WORD_LOAD_CYCLES,
        "lwz of bytes 30 to 33",
    );
    assert_eq!(
        use_gap(lhz(31)),
        use_gap(lhz(16)) + k::PPU_SECTOR_CROSS_HALFWORD_LOAD_CYCLES,
        "lhz of bytes 31 to 32",
    );
}

/// A D-form store at `off`, with r7 = 0.
fn d(insn: fn(i16) -> I) -> impl Fn(i16) -> (I, u64) {
    move |off| (insn(off), 0)
}

/// An X-form store at r3 + r7, with r7 = `off`.
fn x(insn: I) -> impl Fn(i16) -> (I, u64) {
    move |off| (insn, off as u64)
}

/// The cycles from the store that `at` makes at `off` to the next
/// instruction.
fn store_gap(at: impl Fn(i16) -> (I, u64), off: i16) -> u64 {
    store_gap_based(at, off, 0)
}

/// [`store_gap`] with r3 = [`LINE`] + `skew`.
fn store_gap_based(at: impl Fn(i16) -> (I, u64), off: i16, skew: u64) -> u64 {
    let (insn, r7) = at(off);
    use_gap_at(insn, LINE + skew, r7)
}

/// [CBE-Handbook p:730 s:A.1.3.2] the PPE splits a doubleword whose word
/// half still crosses by word before it splits it by byte, so it pays at
/// least the word split.
#[test]
fn a_store_across_a_sector_holds_the_next_instruction_for_the_split_of_its_form() {
    let std = d(|imm| I::Std { rs: 4, ra: 3, imm });
    let stdu = d(|imm| I::Stdu { rs: 4, ra: 3, imm });
    let stdx = x(I::Stdx {
        rs: 4,
        ra: 3,
        rb: 7,
    });
    let stdbrx = x(I::Sdbrx {
        rs: 4,
        ra: 3,
        rb: 7,
    });
    let stdux = x(I::Stdux {
        rs: 4,
        ra: 3,
        rb: 7,
    });
    let stfd = d(|imm| I::Stfd { frs: 4, ra: 3, imm });
    let stfdu = d(|imm| I::Stfdu { frs: 4, ra: 3, imm });
    let stfdux = x(I::Stfdux {
        frs: 4,
        ra: 3,
        rb: 7,
    });
    let stfdx = x(I::Stfdx {
        frs: 4,
        ra: 3,
        rb: 7,
    });
    let stfs = d(|imm| I::Stfs { frs: 4, ra: 3, imm });
    let sth = d(|imm| I::Sth { rs: 4, ra: 3, imm });
    let sthu = d(|imm| I::Sthu { rs: 4, ra: 3, imm });
    let sthux = x(I::Sthux {
        rs: 4,
        ra: 3,
        rb: 7,
    });
    let stw = d(|imm| I::Stw { rs: 4, ra: 3, imm });
    let stwu = d(|imm| I::Stwu { rs: 4, ra: 3, imm });
    let stwux = x(I::Stwux {
        rs: 4,
        ra: 3,
        rb: 7,
    });
    let stwx = x(I::Stwx {
        rs: 4,
        ra: 3,
        rb: 7,
    });
    let word_split = k::PPU_SECTOR_CROSS_STORE_CYCLES;
    let byte_retry = word_split + k::PPU_SECTOR_CROSS_STORE_BYTE_RETRY_CYCLES;
    let indexed = k::PPU_SECTOR_CROSS_INDEXED_STORE_CYCLES;
    let float = k::PPU_SECTOR_CROSS_FLOAT_STORE_CYCLES;
    let half = k::PPU_SECTOR_CROSS_HALFWORD_STORE_CYCLES;
    let word = k::PPU_SECTOR_CROSS_WORD_STORE_CYCLES;
    let stdu_more = k::PPU_SECTOR_CROSS_STDU_CYCLES;
    let stdux_more = k::PPU_SECTOR_CROSS_STDUX_CYCLES;
    let stfdux_more = k::PPU_SECTOR_CROSS_STFDUX_CYCLES;
    let sthux_more = k::PPU_SECTOR_CROSS_STHUX_CYCLES;
    let stwu_more = k::PPU_SECTOR_CROSS_STWU_CYCLES;
    let stwux_more = k::PPU_SECTOR_CROSS_STWUX_CYCLES;
    let rows: [(&str, u64, u64); 33] = [
        ("std 24", store_gap(&std, 24), store_gap(&std, 16)),
        ("std 25", store_gap_based(&std, 24, 1), byte_retry),
        ("std 28", store_gap(&std, 28), word_split),
        ("std 29", store_gap_based(&std, 28, 1), byte_retry),
        ("stdbrx 24", store_gap(&stdbrx, 24), store_gap(&stdbrx, 16)),
        ("stdbrx 28", store_gap(&stdbrx, 28), byte_retry + indexed),
        ("stdu 24", store_gap(&stdu, 24), store_gap(&stdu, 16)),
        ("stdu 28", store_gap(&stdu, 28), word_split + stdu_more),
        (
            "stdu 29",
            store_gap_based(&stdu, 28, 1),
            byte_retry + stdu_more,
        ),
        ("stdux 25", store_gap(&stdux, 25), byte_retry + stdux_more),
        ("stdux 28", store_gap(&stdux, 28), word_split + stdux_more),
        ("stdx 25", store_gap(&stdx, 25), byte_retry + indexed),
        ("stdx 26", store_gap(&stdx, 26), byte_retry + indexed),
        ("stdx 27", store_gap(&stdx, 27), byte_retry + indexed),
        ("stdx 28", store_gap(&stdx, 28), word_split + indexed),
        ("stdx 29", store_gap(&stdx, 29), byte_retry + indexed),
        ("stdx 31", store_gap(&stdx, 31), byte_retry + indexed),
        ("stfd 25", store_gap(&stfd, 25), store_gap(&stfd, 16)),
        ("stfd 28", store_gap(&stfd, 28), float),
        ("stfdu 28", store_gap(&stfdu, 28), float),
        ("stfdux 25", store_gap(&stfdux, 25), store_gap(&stfdux, 16)),
        ("stfdux 28", store_gap(&stfdux, 28), float + stfdux_more),
        ("stfdx 28", store_gap(&stfdx, 28), float),
        ("stfs 30", store_gap(&stfs, 30), store_gap(&stfs, 16)),
        ("sth 30", store_gap(&sth, 30), store_gap(&sth, 16)),
        ("sth 31", store_gap(&sth, 31), half),
        ("sthu 31", store_gap(&sthu, 31), half),
        ("sthux 31", store_gap(&sthux, 31), half + sthux_more),
        ("stw 28", store_gap(&stw, 28), store_gap(&stw, 16)),
        ("stw 30", store_gap(&stw, 30), word),
        ("stwu 29", store_gap(&stwu, 29), word + stwu_more),
        ("stwux 29", store_gap(&stwux, 29), word + stwux_more),
        ("stwx 29", store_gap(&stwx, 29), word),
    ];
    for (store, got, want) in rows {
        assert_eq!(got, want, "{store}: cycles to the next instruction");
    }
}

/// [`use_gap`] for `ld r4,imm(r3)` with r3 = [`LINE`] + `skew`, less the
/// gap of an aligned `ld`.
fn ld_split(imm: i16, skew: u64) -> u64 {
    use_gap_at(ld(imm), LINE + skew, 0) - use_gap(ld(16))
}

/// [`use_gap`] for `ldu r4,imm(r3)` with r3 = [`LINE`] + `skew`, less the
/// gap of an aligned `ldu`.
fn ldu_split(imm: i16, skew: u64) -> u64 {
    let ldu = |imm| I::Ldu { rt: 4, ra: 3, imm };
    use_gap_at(ldu(imm), LINE + skew, 0) - use_gap(ldu(16))
}

/// [`use_gap`] for the fused `ldu r6,8(r3); ldu r4,d(r3)` whose second
/// `ldu` reads at line offset `off`, less the gap of the pair whose second
/// `ldu` reads at the aligned offset 16.
///
/// [PPC-Book1 p:39 s:3.3] an `ldu` writes its effective address to RA, so
/// the second `ldu` adds `d` to the first one's address: `d` is `off` - 8.
/// A nonzero first displacement keeps that chained base visible.
fn ldu_pair_split(off: i16) -> u64 {
    let pair = |off: i16| {
        I::Fused(FusedPair::LduLdu {
            rt1: 6,
            ra1: 3,
            off1: 8,
            rt2: 4,
            ra2: 3,
            off2: off - 8,
        })
    };
    use_gap(pair(off)) - use_gap(pair(16))
}

/// [`use_gap`] for the X-form load `insn` with r7 = `off`, less its gap
/// at the aligned offset 16.
fn x_split(insn: I, off: u64) -> u64 {
    use_gap_with(insn, off) - use_gap_with(insn, 16)
}

#[test]
fn a_doubleword_load_across_a_sector_pays_the_split_of_its_form() {
    let ldbrx = I::Ldbrx {
        rt: 4,
        ra: 3,
        rb: 7,
    };
    let ldux = I::Ldux {
        rt: 4,
        ra: 3,
        rb: 7,
    };
    let split = k::PPU_SECTOR_CROSS_LOAD_CYCLES;
    let indexed = split + k::PPU_SECTOR_CROSS_INDEXED_LOAD_CYCLES;
    let ldu = split + k::PPU_SECTOR_CROSS_LDU_CYCLES;
    let retry = k::PPU_SECTOR_CROSS_BYTE_RETRY_CYCLES;
    let rows: [(&str, u64, u64); 16] = [
        ("ld 25", ld_split(24, 1), split + retry),
        ("ld 28", ld_split(28, 0), split),
        ("ld 29", ld_split(28, 1), split + retry),
        ("ldbrx 28", x_split(ldbrx, 28), indexed + retry),
        ("ldu 25", ldu_split(24, 1), ldu + retry),
        ("ldu 28", ldu_split(28, 0), ldu),
        ("ldu ldu 28", ldu_pair_split(28), ldu),
        ("ldux 28", x_split(ldux, 28), split),
        ("ldux 29", x_split(ldux, 29), split + retry),
        ("ldx 25", x_split(ldx(), 25), indexed + retry),
        ("ldx 26", x_split(ldx(), 26), indexed + retry),
        ("ldx 27", x_split(ldx(), 27), indexed + retry),
        ("ldx 28", x_split(ldx(), 28), indexed),
        ("ldx 29", x_split(ldx(), 29), indexed + retry),
        ("ldx 30", x_split(ldx(), 30), indexed + retry),
        ("ldx 31", x_split(ldx(), 31), indexed + retry),
    ];
    for (load, got, want) in rows {
        assert_eq!(got, want, "{load}: the split over an aligned load");
    }
}
