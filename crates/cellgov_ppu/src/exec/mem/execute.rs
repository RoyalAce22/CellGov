//! The memory-instruction dispatch: one match over every load, store, atomic and cache-block form.

use crate::exec::memory_helpers::{
    buffer_conditional_store, buffer_store, caching_inhibited, check_block_translates, check_store,
    inhibited_load, inhibited_store, load_ze, real_address, LoadPort, Width,
};
use crate::exec::{ExecuteVerdict, PpuFault, PpuInterrupt, ProgramCause};
use crate::instruction::PpuInstruction;
use crate::state::{effective_address, PpuState};
use crate::store_buffer::StoreBuffer;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_sync::ReservedLine;

use cellgov_ps3_abi::hw::ppu::{DCBZ_BLOCK_BYTES, PPU_USER_MSR};

// Every load and store reads and writes memory big-endian.
const _: () = assert!(
    !PPU_USER_MSR.le,
    "the memory arms implement big-endian mode only"
);

use super::helpers::{holds_reservation_for, read_aligned_16, read_quadword_part};
use super::scalar::{load, scalar, store, Scalar};
use super::string::{bytes_before_collision, string_load, string_loads_into, string_store};

/// An invalid form of a load or a store that the PPE refuses with the
/// illegal-instruction program interrupt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InvalidForm {
    /// The mnemonic that the fault names.
    pub(crate) name: &'static str,
    /// The number of bytes that the PPE loads before the collision, from
    /// RT up and four to each GPR.
    pub(crate) ahead: u64,
}

/// The invalid form of `insn`, or `None` for a valid form.
///
/// The caller decides the form of an `lswx`, because its byte count comes
/// from XER. This function gives `None` for each `lswx`, also for an
/// RT=RA or RT=RB form.
///
/// [CBE-Handbook p:254 s:9.5.9] The PPE takes the illegal-instruction interrupt for an invalid form of a load or store with update, a load multiple or a load string.
/// [CBE-Handbook p:254 s:9.5.9] A load multiple is an invalid form when RA is in the range of registers to be loaded or when RA = 0.
/// [PPC-Book1 p:46 s:3.3.5] `lmw` is invalid when RA is in the range of registers to be loaded, including the case RA=0.
/// [PPC-Book1 p:48 s:3.3.6] `lswi` is invalid when RA is in the range of registers to be loaded, including the case RA=0.
/// [PPC-Book1 p:48 s:3.3.6] An `lswx` with RT=RA or RT=RB is an invalid form whatever its byte count.
pub(crate) fn invalid_form(insn: &PpuInstruction) -> Option<InvalidForm> {
    if let Some(form) = scalar(insn) {
        return form
            .invalid_update()
            .map(|name| InvalidForm { name, ahead: 0 });
    }
    match *insn {
        PpuInstruction::Lmw { rt, ra, .. } => (ra == 0 || ra >= rt).then(|| InvalidForm {
            name: "lmw",
            ahead: if ra >= rt { 4 * u64::from(ra - rt) } else { 0 },
        }),
        PpuInstruction::Lswi { rt, ra, nb } => {
            let n = if nb == 0 { 32usize } else { nb as usize };
            string_loads_into(rt, n, ra).then(|| InvalidForm {
                name: "lswi",
                ahead: bytes_before_collision(rt, n, &[ra]),
            })
        }
        _ => None,
    }
}

/// Whether `insn` can write a GPR and then fault. Only `lmw`, `lswi` and
/// `lswx` can.
///
/// Facts: `topic:hw.ppu_load_store.loads_before_fault`.
#[inline]
pub(crate) fn loads_gprs_before_fault(insn: &PpuInstruction) -> bool {
    matches!(
        insn,
        PpuInstruction::Lmw { .. } | PpuInstruction::Lswi { .. } | PpuInstruction::Lswx { .. }
    )
}

/// The GPRs that `insn` loads and keeps when it stops at `verdict`, in
/// load order. Only an `lmw`, `lswi` or `lswx` gives any.
///
/// `state` is the state before `insn` or the state it left: each gives
/// the same GPRs.
///
/// The caller passes no operand that runs from caching-inhibited storage
/// into a byte that no view holds. For such an operand, the verdict names
/// that byte, but the loads stopped at the caching-inhibited one.
///
/// Facts: `topic:hw.ppu_load_store.loads_before_fault`.
pub fn gprs_kept_at_fault(
    insn: &PpuInstruction,
    state: &PpuState,
    verdict: &ExecuteVerdict,
) -> impl Iterator<Item = usize> {
    let ahead = |valid: usize| invalid_form(insn).map_or(valid as u64, |form| form.ahead);
    let (rt, ea, len) = match *insn {
        PpuInstruction::Lmw { rt, ra, imm } => (
            rt,
            state.ea_d_form(ra, imm),
            ahead(4 * (32 - usize::from(rt))),
        ),
        PpuInstruction::Lswi { rt, ra, nb } => (
            rt,
            effective_address(state.ra_or_zero(ra)),
            ahead(if nb == 0 { 32 } else { usize::from(nb) }),
        ),
        PpuInstruction::Lswx { rt, ra, rb } => {
            let n = usize::from(state.xer_tbc());
            let len = lswx_collision(rt, n, ra, rb).unwrap_or(n as u64);
            (rt, state.ea_x_form(ra, rb), len)
        }
        _ => (0, 0, 0),
    };
    let loaded = match verdict {
        ExecuteVerdict::Fault(PpuFault::Interrupt(PpuInterrupt::Program(
            ProgramCause::Illegal(_),
        ))) => len,
        ExecuteVerdict::MemFault(cellgov_mem::MemError::Unmapped(refused)) => {
            refused.addr.wrapping_sub(ea).min(len)
        }
        ExecuteVerdict::Fault(PpuFault::Interrupt(PpuInterrupt::Alignment {
            ea: refused,
            store: false,
        })) => refused.wrapping_sub(ea).min(len),
        _ => 0,
    };
    (0..(loaded / 4) as usize).map(move |i| (usize::from(rt) + i) % 32)
}

/// The bytes that an invalid-form `lswx` of `n` bytes loads ahead of its
/// collision, or `None` when the form is valid.
///
/// The CBE handbook stops the loads only at an RA in the range. The
/// reference console also stops them at an RB in the range.
///
/// [PPC-Book1 p:48 s:3.3.6] An `lswx` is invalid when RA or RB is in the range of registers to be loaded, or when RT=RA or RT=RB.
/// Facts: `topic:hw.ppu_load_store.loads_before_fault`.
pub(super) fn lswx_collision(rt: u8, n: usize, ra: u8, rb: u8) -> Option<u64> {
    let invalid =
        rt == ra || rt == rb || string_loads_into(rt, n, ra) || string_loads_into(rt, n, rb);
    invalid.then(|| bytes_before_collision(rt, n, &[ra, rb]))
}

pub(crate) fn execute(
    insn: &PpuInstruction,
    state: &mut PpuState,
    unit_id: UnitId,
    region_views: &[cellgov_mem::RegionView<'_>],
    effects: &mut Vec<Effect>,
    store_buf: &mut StoreBuffer,
) -> ExecuteVerdict {
    match scalar(insn) {
        Some(Scalar::Load(ea, width, dest, update)) => {
            let mut port = LoadPort::new(region_views, store_buf, effects, unit_id);
            return load(state, &mut port, ea, width, dest, update);
        }
        Some(Scalar::Store(ea, width, src, update)) => {
            return store(state, region_views, store_buf, ea, width, src, update);
        }
        None => {}
    }
    match *insn {
        // [PPC-Book1 p:46 s:3.3.5] lmw D-form: for r=RT..31, GPR[r] =
        // zero-extend(MEM(EA,4)); EA += 4.
        PpuInstruction::Lmw { rt, ra, imm } => {
            let ea = state.ea_d_form(ra, imm);
            // [CBE-Handbook p:254 s:9.5.9] For an RA in the range, the PPE completes the loads up to the colliding register, then takes the illegal-instruction interrupt.
            // A word ahead of RA that refuses its load takes that load's
            // interrupt first. The registers loaded before either interrupt
            // keep their words.
            let invalid = invalid_form(insn);
            let count = match &invalid {
                Some(form) => (form.ahead / 4) as usize,
                None => 32 - rt as usize,
            };
            // [CBE-Handbook p:253 s:9.5.8] An lmw or stmw operand that is not word-aligned takes the alignment interrupt.
            // [CBE-Handbook p:290 s:9.10] An lmw alignment interrupt outranks a page-fault data storage interrupt.
            if count != 0 && ea & 3 != 0 {
                return ExecuteVerdict::Fault(PpuFault::alignment(ea, false));
            }
            let mut port = LoadPort::new(region_views, store_buf, effects, unit_id);
            match (
                load_multiple(state, &mut port, rt as usize, ea, count),
                invalid,
            ) {
                (ExecuteVerdict::Continue, Some(form)) => {
                    ExecuteVerdict::Fault(PpuFault::illegal(form.name))
                }
                (verdict, _) => verdict,
            }
        }
        // [PPC-Book1 p:46 s:3.3.5] stmw D-form: for r=RS..31, MEM(EA,4) = low32(GPR[r]); EA += 4.
        PpuInstruction::Stmw { rs, ra, imm } => {
            let first = rs as usize;
            let ea = state.ea_d_form(ra, imm);
            if ea & 3 != 0 {
                return ExecuteVerdict::Fault(PpuFault::alignment(ea, true));
            }
            let len = 4 * (32 - first) as u64;
            if caching_inhibited(region_views, ea, len) {
                return inhibited_store(region_views, ea, ea, len);
            }
            let gpr = *state.gpr.as_array();
            let words = (first..32).map(|r| (ea.wrapping_add(4 * (r - first) as u64), 4, gpr[r]));
            store_prechecked(store_buf, region_views, 32 - first, words, "stmw word")
        }

        // [PPC-Book1 p:48 s:3.3.6] A load string moves N bytes, four to
        // each GPR, left to right into the low 32 bits of successive
        // GPRs. It zeroes the high 32 bits. The register sequence wraps
        // at r31 -> r0. lswi takes N from NB (0 means 32), and lswx
        // takes N from XER[57:63].
        // [PPC-Book1 p:49 s:3.3.6] A store string moves N bytes from the
        // low 32 bits of each GPR the same way, and stswi and stswx take
        // N as the loads do. A count of 0 stores nothing.
        // [PPC-Book1 p:48 s:3.3.6] A load string with RA in the range of registers it loads, RA=0 included, is invalid; for lswx so is RB in the range, or RT=RA or RT=RB.
        // The reference console ends the process on lswi with RA in the
        // range and on lswx with RA or RB in the range.
        PpuInstruction::Lswi { rt, ra, nb } => {
            let n = if nb == 0 { 32usize } else { nb as usize };
            // [PPC-Book1 p:15 s:1.12.2] In 32-bit mode only the low 32 bits of an address sum address storage.
            let base = effective_address(state.ra_or_zero(ra));
            if let Some(InvalidForm { name, ahead }) = invalid_form(insn) {
                let mut port = LoadPort::new(region_views, store_buf, effects, unit_id);
                return invalid_string_load(state, &mut port, rt, base, ahead, name);
            }
            let mut port = LoadPort::new(region_views, store_buf, effects, unit_id);
            string_load(state, &mut port, rt as usize, base, n)
        }
        PpuInstruction::Lswx { rt, ra, rb } => {
            let n = state.xer_tbc() as usize;
            let base = state.ea_x_form(ra, rb);
            if let Some(ahead) = lswx_collision(rt, n, ra, rb) {
                let mut port = LoadPort::new(region_views, store_buf, effects, unit_id);
                return invalid_string_load(state, &mut port, rt, base, ahead, "lswx");
            }
            // The PPE loads one byte when the count is zero.
            // Facts: `topic:hw.ppu_load_store.lswx`.
            let n = n.max(1);
            let mut port = LoadPort::new(region_views, store_buf, effects, unit_id);
            string_load(state, &mut port, rt as usize, base, n)
        }
        PpuInstruction::Stswi { rs, ra, nb } => {
            let n = if nb == 0 { 32usize } else { nb as usize };
            let base = effective_address(state.ra_or_zero(ra));
            if caching_inhibited(region_views, base, n as u64) {
                return inhibited_store(region_views, base, base, n as u64);
            }
            string_store(state, region_views, store_buf, rs as usize, base, n)
        }
        // [PPC-Book1 p:49 s:3.3.6] A zero count stores no byte, so it has no operand to refuse.
        PpuInstruction::Stswx { rs, ra, rb } => {
            let base = state.ea_x_form(ra, rb);
            let n = state.xer_tbc() as usize;
            if caching_inhibited(region_views, base, n as u64) {
                return inhibited_store(region_views, base, base, n as u64);
            }
            string_store(state, region_views, store_buf, rs as usize, base, n)
        }

        // Atomic load-reserve / store-conditional
        // [PPC-Book2 p:24 s:3.3] lwarx/ldarx: load + set RESERVE, RESERVE_ADDR = real_addr(EA); EA must be naturally aligned.
        PpuInstruction::Ldarx { rt, ra, rb } => {
            let ea = state.ea_x_form(ra, rb);
            state.ldarx_executed = state.ldarx_executed.wrapping_add(1);
            load_reserve(
                state,
                region_views,
                store_buf,
                effects,
                unit_id,
                rt,
                ea,
                Width::B8,
            )
        }
        PpuInstruction::Lwarx { rt, ra, rb } => {
            let ea = state.ea_x_form(ra, rb);
            state.lwarx_executed = state.lwarx_executed.wrapping_add(1);
            load_reserve(
                state,
                region_views,
                store_buf,
                effects,
                unit_id,
                rt,
                ea,
                Width::B4,
            )
        }
        // [PPC-Book2 p:25 s:3.3] stwcx./stdcx.: if RESERVE && RESERVE_ADDR == real_addr(EA) then store + CR0 = 0b00||1||XER[SO], else CR0 = 0b00||0||XER[SO]; reservation cleared.
        PpuInstruction::Stdcx { rs, ra, rb } => {
            let ea = state.ea_x_form(ra, rb);
            let v = store_conditional(state, region_views, store_buf, effects, rs, ea, Width::B8);
            if v == ExecuteVerdict::Continue {
                state.stdcx_executed = state.stdcx_executed.wrapping_add(1);
            }
            v
        }
        PpuInstruction::Stwcx { rs, ra, rb } => {
            let ea = state.ea_x_form(ra, rb);
            let v = store_conditional(state, region_views, store_buf, effects, rs, ea, Width::B4);
            if v == ExecuteVerdict::Continue {
                state.stwcx_executed = state.stwcx_executed.wrapping_add(1);
            }
            v
        }

        // Vector loads / stores
        // [CBE-Handbook p:744 s:A.3] PPE-only VMX additions lvlx/lvrx/stvlx/stvrx: unaligned vector load/store helpers.
        // [CBE-Handbook p:744 s:A.3.3] lvlxl / lvrxl: identical to lvlx / lvrx,
        // with the LRU cache hint that CellGov's no-cache model ignores.
        // [CBE-Handbook p:290 s:9.10] A VSU load or store, left or right, that references caching-inhibited storage takes the alignment interrupt.
        // [CBE-Handbook p:744 s:A.3.3 Table A-9] Note 4: lvlx and lvrx access data only up to a 16-byte boundary.
        // So lvlx reads the bytes from EA to the end of the quadword, and
        // lvrx reads the bytes from the start of the quadword to EA.
        PpuInstruction::Lvlx { vt, ra, rb } | PpuInstruction::Lvlxl { vt, ra, rb } => {
            let addr = state.ea_x_form(ra, rb);
            if caching_inhibited(region_views, addr, 16 - (addr & 15)) {
                return inhibited_load(region_views, addr, addr, 16 - (addr & 15));
            }
            let mut port = LoadPort::new(region_views, store_buf, effects, unit_id);
            let val = match read_quadword_part(&mut port, addr & !15u64, (addr & 15) as usize..16) {
                Ok(v) => v,
                Err(ea) => return ExecuteVerdict::MemFault(ea),
            };
            let shift = ((addr & 15) * 8) as u32;
            state.set_vr(vt as usize, if shift == 0 { val } else { val << shift });
            ExecuteVerdict::Continue
        }
        PpuInstruction::Lvrx { vt, ra, rb } | PpuInstruction::Lvrxl { vt, ra, rb } => {
            let addr = state.ea_x_form(ra, rb);
            let lo = addr & 15;
            // [CBE-Handbook p:744 s:A.3.3 Table A-9] a quadword-aligned
            // lvrx makes no attempt to access storage and delivers
            // zero, so it neither faults on an unmapped line nor
            // records a read of one.
            if lo == 0 {
                state.set_vr(vt as usize, 0);
                return ExecuteVerdict::Continue;
            }
            if caching_inhibited(region_views, addr & !15u64, lo) {
                return inhibited_load(region_views, addr, addr & !15u64, lo);
            }
            let mut port = LoadPort::new(region_views, store_buf, effects, unit_id);
            let val = match read_quadword_part(&mut port, addr & !15u64, 0..lo as usize) {
                Ok(v) => v,
                Err(ea) => return ExecuteVerdict::MemFault(ea),
            };
            state.set_vr(vt as usize, val >> ((16 - lo) * 8) as u32);
            ExecuteVerdict::Continue
        }
        // [AltiVec-PEM p:6-21 s:6.2] Load Vector Indexed (lvx, X-form): EA = ((RA|0)+(RB)) & ~0xF; MEM(EA,16) -> vT.
        // [AltiVec-PEM p:6-23 s:6.2] lvxl: same semantics as lvx; the "Last" suffix is a cache LRU
        // hint that CellGov's no-cache model ignores.
        // The console fills every lane of an lvebx, lvehx or lvewx from the aligned
        // quadword, so each element load is an lvx of EA & ~15.
        // Facts: `topic:hw.ppu_vector.vector_element_loads`.
        PpuInstruction::Lvx { vt, ra, rb }
        | PpuInstruction::Lvxl { vt, ra, rb }
        | PpuInstruction::Lvebx { vt, ra, rb }
        | PpuInstruction::Lvehx { vt, ra, rb }
        | PpuInstruction::Lvewx { vt, ra, rb } => {
            let ea = state.ea_x_form(ra, rb) & !15u64;
            let mut port = LoadPort::new(region_views, store_buf, effects, unit_id);
            let val = match read_aligned_16(&mut port, ea) {
                Ok(v) => v,
                Err(ea) => return ExecuteVerdict::MemFault(ea),
            };
            state.set_vr(vt as usize, val);
            ExecuteVerdict::Continue
        }
        // [AltiVec-PEM p:6-21 s:6.2] lvsl: VRT[i] = sh + i for i in 0..16, where sh = EA[60:63].
        PpuInstruction::Lvsl { vt, ra, rb } => {
            let sh = (state.ea_x_form(ra, rb) & 0xF) as u8;
            let mut bytes = [0u8; 16];
            for (i, b) in bytes.iter_mut().enumerate() {
                *b = sh.wrapping_add(i as u8);
            }
            state.set_vr(vt as usize, u128::from_be_bytes(bytes));
            ExecuteVerdict::Continue
        }
        // [AltiVec-PEM p:6-22 s:6.2] lvsr: VRT[i] = 16 + i - sh for i in 0..16, where sh = EA[60:63].
        PpuInstruction::Lvsr { vt, ra, rb } => {
            let sh = (state.ea_x_form(ra, rb) & 0xF) as u8;
            let mut bytes = [0u8; 16];
            for (i, b) in bytes.iter_mut().enumerate() {
                *b = 16u8.wrapping_add(i as u8).wrapping_sub(sh);
            }
            state.set_vr(vt as usize, u128::from_be_bytes(bytes));
            ExecuteVerdict::Continue
        }
        // [AltiVec-PEM p:6-29 s:6.2] stvebx: byte at byte-position (EA & 0xF) of VS -> MEM(EA, 1).
        PpuInstruction::Stvebx { vs, ra, rb } => {
            let ea = state.ea_x_form(ra, rb);
            let m = (ea & 0xF) as usize;
            let byte = state.vr[vs as usize].to_be_bytes()[m];
            buffer_store(store_buf, region_views, ea, 1, byte as u64)
        }
        // [AltiVec-PEM p:6-30 s:6.2] stvehx: halfword at lane (EA & 0xE) of VS -> MEM(EA & ~1, 2).
        PpuInstruction::Stvehx { vs, ra, rb } => {
            let ea = state.ea_x_form(ra, rb) & !1u64;
            let m = (ea & 0xF) as usize;
            let bytes = state.vr[vs as usize].to_be_bytes();
            let val = u16::from_be_bytes([bytes[m], bytes[m + 1]]);
            buffer_store(store_buf, region_views, ea, 2, val as u64)
        }
        // [AltiVec-PEM p:6-31 s:6.2] stvewx: word at lane (EA & 0xC) of VS -> MEM(EA & ~3, 4).
        PpuInstruction::Stvewx { vs, ra, rb } => {
            let ea = state.ea_x_form(ra, rb) & !3u64;
            let m = (ea & 0xF) as usize;
            let bytes = state.vr[vs as usize].to_be_bytes();
            let val = u32::from_be_bytes([bytes[m], bytes[m + 1], bytes[m + 2], bytes[m + 3]]);
            buffer_store(store_buf, region_views, ea, 4, val as u64)
        }
        // [CBE-Handbook p:744 s:A.3.3] stvlx / stvrx: partial-vector stores. stvlx writes
        // the high `16 - (EA & 0xF)` bytes at EA; stvrx writes the low `EA & 0xF` bytes
        // at the aligned line below EA.
        // [CBE-Handbook p:744 s:A.3.3] stvlxl / stvrxl: identical to stvlx / stvrx; the
        // "Last" suffix is an LRU cache hint CellGov's no-cache model ignores.
        PpuInstruction::Stvlx { vs, ra, rb } | PpuInstruction::Stvlxl { vs, ra, rb } => {
            let ea = state.ea_x_form(ra, rb);
            let count = 16 - (ea & 0xF) as usize;
            if caching_inhibited(region_views, ea, count as u64) {
                return inhibited_store(region_views, ea, ea, count as u64);
            }
            let bytes = state.vr[vs as usize].to_be_bytes();
            let stores = (0..count).map(|i| (ea + i as u64, 1, u64::from(bytes[i])));
            store_prechecked(store_buf, region_views, count, stores, "stvlx byte")
        }
        PpuInstruction::Stvrx { vs, ra, rb } | PpuInstruction::Stvrxl { vs, ra, rb } => {
            let ea = state.ea_x_form(ra, rb);
            let m = (ea & 0xF) as usize;
            if m == 0 {
                return ExecuteVerdict::Continue;
            }
            let aligned = ea & !15u64;
            if caching_inhibited(region_views, aligned, m as u64) {
                return inhibited_store(region_views, ea, aligned, m as u64);
            }
            let bytes = state.vr[vs as usize].to_be_bytes();
            let stores = (0..m).map(|i| (aligned + i as u64, 1, u64::from(bytes[16 - m + i])));
            store_prechecked(store_buf, region_views, m, stores, "stvrx byte")
        }
        // [AltiVec-PEM p:6-28 s:6.2] Store Vector Indexed (stvx, X-form): EA = ((RA|0)+(RB)) & ~0xF; vS -> MEM(EA,16).
        // [AltiVec-PEM p:6-33 s:6.2] stvxl: identical to stvx; the LRU "Last" suffix is a cache
        // hint CellGov's no-cache model ignores.
        PpuInstruction::Stvx { vs, ra, rb } | PpuInstruction::Stvxl { vs, ra, rb } => {
            let ea = state.ea_x_form(ra, rb) & !15u64;
            // Split into two 8-byte halves so the reservation
            // clear-sweep in buffer_store covers both.
            let v = state.vr[vs as usize];
            let halves = [(ea, 8, (v >> 64) as u64), (ea + 8, 8, v as u64)];
            store_prechecked(store_buf, region_views, 2, halves.into_iter(), "stvx half")
        }

        // Cache control
        // [PPC-Book2 p:20 s:3.2] Data Cache Block set to Zero (dcbz, X-form): zero the block of size n containing EA; treated as a Store.
        PpuInstruction::Dcbz { ra, rb } => {
            let target = state.ea_x_form(ra, rb);
            let ea = target & !(DCBZ_BLOCK_BYTES as u64 - 1);
            // [CBE-Handbook p:147 s:6.1.6.4] A dcbz to caching-inhibited storage takes an alignment interrupt.
            // `inhibited_store` orders it against a refusal. A block that
            // no region holds faults as unmapped first: an untranslated
            // page has no caching attribute.
            if caching_inhibited(region_views, ea, DCBZ_BLOCK_BYTES as u64) {
                return inhibited_store(region_views, target, ea, DCBZ_BLOCK_BYTES as u64);
            }
            if let Err(e) = check_store(region_views, ea, DCBZ_BLOCK_BYTES as u64) {
                return ExecuteVerdict::StoreFault(e);
            }
            const DCBZ_STORES: usize = DCBZ_BLOCK_BYTES / 8;
            let zeros = (0..DCBZ_STORES).map(|i| (ea + (i as u64) * 8, 8, 0));
            let v = store_prechecked(store_buf, region_views, DCBZ_STORES, zeros, "dcbz");
            if v == ExecuteVerdict::Continue {
                state.dcbz_executed = state.dcbz_executed.wrapping_add(1);
            }
            v
        }
        // [PPC-Book2 p:18 s:3.2.1] icbi is treated as a Load for translation and protection.
        // [PPC-Book2 p:21 s:3.2.2] dcbst and dcbf are treated as a Load.
        // [CBE-Handbook p:249 s:9.5.3] the PPE takes a data storage interrupt for icbi, dcbst and dcbf.
        PpuInstruction::Dcbst { ra, rb }
        | PpuInstruction::Dcbf { ra, rb, .. }
        | PpuInstruction::Icbi { ra, rb } => {
            match check_block_translates(region_views, state.ea_x_form(ra, rb)) {
                Ok(()) => ExecuteVerdict::Continue,
                Err(e) => ExecuteVerdict::MemFault(e),
            }
        }

        _ => unreachable!("mem::execute called with non-memory variant"),
    }
}

/// Runs the invalid-form load string `name` from `base` into GPRs from
/// `rt` up, which loads `ahead` bytes before the collision.
///
/// The verdict is the illegal-instruction fault, or the storage or
/// alignment fault of one of those bytes. At the illegal-instruction
/// fault, the registers loaded before it keep their bytes. At the other
/// faults, they keep what [`string_load`] leaves in them.
///
/// [CBE-Handbook p:254 s:9.5.9] For an invalid form whose RA is in the range, the PPE completes the loads up to the collision and takes the interrupt there.
/// Facts: `topic:hw.ppu_load_store.loads_before_fault`.
fn invalid_string_load(
    state: &mut PpuState,
    port: &mut LoadPort<'_, '_>,
    rt: u8,
    base: u64,
    ahead: u64,
    name: &'static str,
) -> ExecuteVerdict {
    match string_load(state, port, rt as usize, base, ahead as usize) {
        ExecuteVerdict::Continue => ExecuteVerdict::Fault(PpuFault::illegal(name)),
        v => v,
    }
}

/// Loads `count` words from `ea` into the low 32 bits of GPRs from `rt`
/// up, and zeroes their high 32 bits. A fault part way keeps the registers
/// already loaded.
///
/// [CBE-Handbook p:253 s:9.5.8] An lmw operand in caching-inhibited storage takes the alignment interrupt.
/// Facts: `topic:hw.ppu_load_store.loads_before_fault`.
fn load_multiple(
    state: &mut PpuState,
    port: &mut LoadPort<'_, '_>,
    rt: usize,
    ea: u64,
    count: usize,
) -> ExecuteVerdict {
    let inhibited = port.inhibited(ea, 4 * count as u64);
    for i in 0..count {
        let at = ea.wrapping_add(4 * i as u64);
        if inhibited && port.inhibited(at, 4) {
            return port.inhibited_load(at, 4 * (count - i) as u64);
        }
        match load_ze(port, at, Width::B4) {
            Ok(word) => state.set_gpr(rt + i, word),
            Err(e) => return ExecuteVerdict::MemFault(e),
        }
    }
    ExecuteVerdict::Continue
}

/// lwarx / ldarx after the counter bump: alignment fault, load, then the
/// reservation and its `ReservationAcquire` effect.
#[inline]
#[allow(clippy::too_many_arguments)]
fn load_reserve(
    state: &mut PpuState,
    region_views: &[cellgov_mem::RegionView<'_>],
    store_buf: &StoreBuffer,
    effects: &mut Vec<Effect>,
    unit_id: UnitId,
    rt: u8,
    ea: u64,
    width: Width,
) -> ExecuteVerdict {
    if ea & u64::from(width.bytes() - 1) != 0 {
        return ExecuteVerdict::Fault(PpuFault::alignment(ea, false));
    }
    // [CBE-Handbook p:253 s:9.5.8] An lwarx, ldarx, stwcx. or stdcx. operand in caching-inhibited storage takes the alignment interrupt.
    if caching_inhibited(region_views, ea, u64::from(width.bytes())) {
        return inhibited_load(region_views, ea, ea, u64::from(width.bytes()));
    }
    let loaded = load_ze(
        &mut LoadPort::new(region_views, store_buf, effects, unit_id),
        ea,
        width,
    );
    match loaded {
        Ok(val) => {
            state.set_gpr(rt as usize, val);
            // The reservation is on the real granule, so two aliases of
            // it name one reservation.
            let line = ReservedLine::containing(real_address(region_views, ea));
            state.set_reservation(Some(line));
            effects.push(Effect::ReservationAcquire {
                line_addr: line.addr(),
                source: unit_id,
            });
            ExecuteVerdict::Continue
        }
        Err(ea) => ExecuteVerdict::MemFault(ea),
    }
}

/// Runs `stwcx.` or `stdcx.`; the caller counts it on `Continue`.
///
/// The local reservation is authoritative: cross-unit clears happen at
/// step start, and the unit's own stores leave it.
#[inline]
fn store_conditional(
    state: &mut PpuState,
    region_views: &[cellgov_mem::RegionView<'_>],
    store_buf: &mut StoreBuffer,
    effects: &[Effect],
    rs: u8,
    ea: u64,
    width: Width,
) -> ExecuteVerdict {
    let size = width.bytes();
    if ea & u64::from(size - 1) != 0 {
        return ExecuteVerdict::Fault(PpuFault::alignment(ea, true));
    }
    // [CBE-Handbook p:249 s:9.5.3] The PPE raises the data storage
    // interrupt whether or not the store would update storage.
    // `inhibited_store` orders it against the alignment interrupt.
    if caching_inhibited(region_views, ea, u64::from(size)) {
        return inhibited_store(region_views, ea, ea, u64::from(size));
    }
    if let Err(e) = check_store(region_views, ea, u64::from(size)) {
        return ExecuteVerdict::StoreFault(e);
    }
    let success = holds_reservation_for(state, real_address(region_views, ea));
    // [PPC-Book2 p:25 s:3.3.2 Atomic Update Primitives] CR0 = 0b00 || n || XER[SO].
    let so = u8::from(state.xer_so());
    if success {
        // Buffered so the `ConditionalStore` lands in program
        // order (see `StoreBuffer::insert_conditional`); the
        // capacity check comes before CR0 so a full buffer
        // retries with CR0 and the reservation untouched.
        if !store_buf.has_capacity_for(1) {
            return ExecuteVerdict::BufferFull;
        }
        state.set_cr_field(0, 0b0010 | so);
        let value = match width {
            Width::B8 => state.gpr[rs as usize],
            _ => u64::from(state.gpr[rs as usize] as u32),
        };
        let staged = buffer_conditional_store(store_buf, ea, size, value, effects.len());
        debug_assert!(
            staged != ExecuteVerdict::BufferFull,
            "store-conditional insert after has_capacity_for(1) passed"
        );
        if staged != ExecuteVerdict::Continue {
            return staged;
        }
    } else {
        state.set_cr_field(0, so);
    }
    state.set_reservation(None);
    ExecuteVerdict::Continue
}

/// Stage `count` stores of `(ea, size, value)` behind one capacity
/// check and one address check, so neither a `BufferFull` nor a fault
/// leaves part of the instruction staged; a retry would duplicate the
/// earlier writes.
#[inline]
pub(in crate::exec) fn store_prechecked(
    store_buf: &mut StoreBuffer,
    region_views: &[cellgov_mem::RegionView<'_>],
    count: usize,
    stores: impl Iterator<Item = (u64, u8, u64)> + Clone,
    what: &str,
) -> ExecuteVerdict {
    for (ea, size, _) in stores.clone() {
        if let Err(e) = check_store(region_views, ea, u64::from(size)) {
            return ExecuteVerdict::StoreFault(e);
        }
    }
    if !store_buf.has_capacity_for(count) {
        return ExecuteVerdict::BufferFull;
    }
    for (ea, size, value) in stores {
        let v = buffer_store(store_buf, region_views, ea, size, value);
        debug_assert!(
            v != ExecuteVerdict::BufferFull,
            "{what} store failed after capacity pre-check"
        );
        if v != ExecuteVerdict::Continue {
            return v;
        }
    }
    ExecuteVerdict::Continue
}
