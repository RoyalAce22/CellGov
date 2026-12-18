//! Effective to real address translation: real addressing mode, or the
//! SLB and the hashed page table.

use cellgov_ps3_abi::hw::ppu_mmu::{
    HASH_BITS, HASH_INDEX_MIN_BITS, PPE_PTE_AVPN, PPE_PTE_LP, PPE_PTE_RPN, PPE_REAL_ADDRESS_BITS,
    PTEG_BYTES, PTE_BYTES, PTE_C, PTE_C_BYTE, PTE_C_BYTE_MASK, PTE_G, PTE_H, PTE_I, PTE_L, PTE_N,
    PTE_PP, PTE_R, PTE_R_BYTE, PTE_R_BYTE_MASK, PTE_V, REAL_MODE_IGNORED_EA, SDR1_HTABORG,
    SDR1_HTABSIZE, SEGMENT_LOG2, SLB_KP, SLB_KS, SLB_L, SLB_N, SMALL_PAGE_LOG2,
};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_HV, MSR_IR, PPE_SLB_LP};

use crate::exec::{PpuFault, PpuInterrupt};
use crate::supervisor::{SlbEntry, SupervisorState};

/// What an access does with the storage it reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// A load, or any access that reads without writing.
    Load,
    /// A store, `dcbz` or conditional store.
    Store,
    /// An instruction fetch.
    Fetch,
}

/// One block of effective addresses that maps onto contiguous real
/// addresses with one set of attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Translation {
    /// The block's first effective address.
    pub ea: u64,
    /// The real address of [`Self::ea`].
    pub ra: u64,
    /// The block's length in bytes.
    pub len: u64,
    /// Whether a store may write the block.
    pub writable: bool,
    /// Whether the block is caching-inhibited storage.
    pub inhibited: bool,
    /// Whether the PPE treats the block as guarded storage.
    ///
    /// A cacheable block is never guarded, whatever its entry's G bit.
    pub guarded: bool,
    /// Whether the block's page table entry has its change bit set.
    ///
    /// A real mode block has no entry and holds `true`.
    pub changed: bool,
}

impl Translation {
    /// The real address of `ea`, or `None` when the block does not hold it.
    pub fn real(&self, ea: u64) -> Option<u64> {
        let off = ea.wrapping_sub(self.ea);
        (off < self.len).then(|| self.ra + off)
    }
}

/// The page table entry that a search matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryHit {
    /// The entry's real address.
    pub addr: u64,
    /// The entry's doubleword 1.
    pub d1: u64,
}

impl EntryHit {
    /// The byte write that sets the entry's R bit, as the byte's real
    /// address and its new value, or `None` when R is 1.
    ///
    /// [PPC-Book3 p:43 s:4.9] The processor writes R or C only when the new value differs from the old.
    /// [PPC-Book3 p:2 s:1.3.2] When the processor writes a field of an architected table, no other defined field changes.
    pub fn reference_write(&self) -> Option<(u64, u8)> {
        self.bit_write(PTE_R, PTE_R_BYTE, PTE_R_BYTE_MASK)
    }

    /// The byte write that sets the entry's C bit, or `None` when C is 1.
    /// See [`Self::reference_write`].
    pub fn change_write(&self) -> Option<(u64, u8)> {
        self.bit_write(PTE_C, PTE_C_BYTE, PTE_C_BYTE_MASK)
    }

    /// Whether an entry byte write at real address `ra` is a C write, as
    /// [`Self::change_write`] gives, and not an R write.
    ///
    /// [PPC-Book3 p:38 s:4.5.3] A PTEG's real address ends in seven 0 bits, so each 16-byte entry starts on a 16-byte boundary.
    pub fn is_change_write(ra: u64) -> bool {
        ra % PTE_BYTES as u64 == PTE_C_BYTE as u64
    }

    /// The write of byte `byte` of the entry with `mask` set, or `None`
    /// when `bit` of doubleword 1 is set.
    fn bit_write(&self, bit: u64, byte: usize, mask: u8) -> Option<(u64, u8)> {
        if self.d1 & bit != 0 {
            return None;
        }
        let old = self.d1.to_be_bytes()[byte - PTE_BYTES / 2];
        Some((self.addr + byte as u64, old | mask))
    }
}

/// What the PP bits and the key allow.
///
/// [PPC-Book3 p:45 s:4.10.1] Figure 30: with key 0, PP 11 is read only and the rest read/write; with key 1, PP 00 is no access, 10 read/write, and 01 and 11 read only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Authority {
    None,
    ReadOnly,
    ReadWrite,
}

fn authority(key: bool, pp: u64) -> Authority {
    match (key, pp) {
        (false, 0b11) | (true, 0b01) | (true, 0b11) => Authority::ReadOnly,
        (true, 0b00) => Authority::None,
        _ => Authority::ReadWrite,
    }
}

/// The translation of `ea` for `access` on a thread with supervisor
/// registers `sup`, and the page table entry its search matched.
///
/// `pteg` reads one half of the page table entry group at a real address
/// ([`PtegHalf`]), or gives `None` where the half cannot be read. The
/// search finds no matching entry in a half that `pteg` gives as `None`.
/// It asks for a group's odd half only when the even half holds no match.
///
/// The entry is `Some` when the search matches an entry, also for a
/// refused access, and `None` otherwise. The function writes no entry:
/// the caller makes the R and C writes that [`EntryHit`] gives.
///
/// The result's error is the storage or segment interrupt the access
/// takes, or the stop CellGov makes:
/// - a real mode access with MSR\[HV\] = 1: the unmodelled stop
///   [`HYPERVISOR_REAL_MODE`];
/// - a real mode access at or past the real mode limit: the storage
///   interrupt with the protection cause;
/// - no SLB entry for the segment: the segment interrupt;
/// - an SLB entry while the partition holds no page table: the
///   unmodelled stop [`NO_LOADED_PAGE_TABLE`];
/// - no page table entry for the page: the storage interrupt with the
///   not-found cause;
/// - a page the access may not reach: the storage interrupt with the
///   protection or no-execute cause.
pub fn translate_entry(
    ea: u64,
    access: Access,
    sup: &SupervisorState,
    pteg: impl Fn(u64, PtegHalf) -> Option<[u8; PTEG_HALF_BYTES]>,
) -> (Result<Translation, PpuFault>, Option<EntryHit>) {
    let relocate = match access {
        Access::Fetch => MSR_IR,
        Access::Load | Access::Store => MSR_DR,
    };
    if sup.msr & relocate != 0 {
        virtual_mode(ea, access, sup, pteg)
    } else if sup.msr & MSR_HV != 0 {
        (Err(PpuFault::Unmodelled(HYPERVISOR_REAL_MODE)), None)
    } else {
        (real_mode(ea, access, sup).map_err(PpuFault::from), None)
    }
}

/// The unmodelled stop of a real mode access with MSR\[HV\] = 1.
///
/// The PPU runs no hypervisor code, because CellGov is the hypervisor. So
/// the model holds no HRMOR and does not model the two hypervisor real
/// modes. The model also holds no HID6\[RMSC\] and no LPCR\[RMI\], which
/// set the guarded and caching-inhibited attributes only in these modes.
///
/// [PPC-Book3 p:90 s:8.2] The Real Mode Storage Control facility marks storage as non-Guarded only in hypervisor real addressing mode.
/// [PPC-Book3 p:29 s:4.2.6] With MSR\[HV\] = 1, the HRMOR offsets an access with EA bit 0 = 0, and an access with EA bit 0 = 1 uses EA bits 2:63 as the real address.
/// [CBE-Handbook p:99 s:4.2.8.1] Table 4-8: the PPE's hypervisor offset mode ORs the HRMOR into the EA, and its hypervisor real mode uses EA bits 22:63 as the real address.
pub(crate) const HYPERVISOR_REAL_MODE: &str = "real addressing mode in hypervisor state";

/// The unmodelled stop of a page table search while the partition holds
/// no page table that the hypervisor loaded.
///
/// Until the kernel selects an address space, the hypervisor's page table
/// for the thread is in the hypervisor's own memory. The model holds no
/// address and no entries for that table.
pub(crate) const NO_LOADED_PAGE_TABLE: &str =
    "a page table search while the partition holds no page table that the hypervisor loaded";

/// The interrupt for a refused access at `ea`.
fn refusal(ea: u64, access: Access, cause: Refusal) -> PpuInterrupt {
    match access {
        Access::Fetch => match cause {
            Refusal::Segment => PpuInterrupt::InstructionSegment,
            Refusal::NotFound => PpuInterrupt::InstructionStorage {
                no_execute: false,
                protection: false,
            },
            Refusal::NoExecute => PpuInterrupt::InstructionStorage {
                no_execute: true,
                protection: false,
            },
            Refusal::Protection => PpuInterrupt::InstructionStorage {
                no_execute: false,
                protection: true,
            },
        },
        Access::Load | Access::Store => {
            let store = access == Access::Store;
            match cause {
                Refusal::Segment => PpuInterrupt::DataSegment { ea, store },
                Refusal::NotFound | Refusal::NoExecute => PpuInterrupt::DataStorage {
                    ea,
                    store,
                    protection: false,
                },
                Refusal::Protection => PpuInterrupt::DataStorage {
                    ea,
                    store,
                    protection: true,
                },
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Refusal {
    Segment,
    NotFound,
    NoExecute,
    Protection,
}

/// Offset real mode: EA bits 2:63 below the limit, ORed with the offset,
/// and cut to the PPE's 42 real address bits.
///
/// The block is the aligned span that holds `ea`, as long as the limit or
/// the real address space, whichever is smaller. The partition's offset
/// is a multiple of the limit, so the OR is an add.
///
/// [PPC-Book3 p:30 s:4.2.6.2] An EA whose bits 2:63 are at or above the RMLR limit causes a storage exception, and an EA below it reaches the low-order m bits of EA bits 2:63 ORed with the RMOR.
/// [PPC-Book3 p:46 s:4.10.2] Figure 31: with LPES1 = 1 and MSR\[HV\] = 0, an access below the limit is read/write and any other access is not permitted.
/// [CBE-Handbook p:98 s:4.2.8] Real mode ignores the EA bits above the real address range when it forms the RA.
/// [CBE-Handbook p:99 s:4.2.8.1] Table 4-9: a real mode access has PP 10 and C = 1.
/// [PPC-Book3 p:30 s:4.2.6.3] A real mode access out of hypervisor state is not Caching Inhibited and not Guarded.
fn real_mode(ea: u64, access: Access, sup: &SupervisorState) -> Result<Translation, PpuInterrupt> {
    let part = &sup.partition;
    if ea & !REAL_MODE_IGNORED_EA >= part.rm_limit() {
        return Err(refusal(ea, access, Refusal::Protection));
    }
    let ra_mask = (1u64 << PPE_REAL_ADDRESS_BITS) - 1;
    let len = part.rm_limit().min(ra_mask + 1);
    Ok(Translation {
        ea: ea & !(len - 1),
        ra: part.rm_offset() & ra_mask,
        len,
        writable: true,
        inhibited: false,
        guarded: false,
        changed: true,
    })
}

/// The SLB entry that translates `ea`.
///
/// [PPC-Book3 p:34 s:4.4.2] An SLB entry matches when V = 1 and its ESID equals EA bits 0:35.
fn segment(sup: &SupervisorState, ea: u64) -> Option<&SlbEntry> {
    let esid = ea >> SEGMENT_LOG2;
    sup.slb
        .iter()
        .find(|e| e.valid() && e.esid_v >> SEGMENT_LOG2 == esid)
}

fn virtual_mode(
    ea: u64,
    access: Access,
    sup: &SupervisorState,
    pteg: impl Fn(u64, PtegHalf) -> Option<[u8; PTEG_HALF_BYTES]>,
) -> (Result<Translation, PpuFault>, Option<EntryHit>) {
    let Some(slbe) = segment(sup, ea) else {
        return (Err(refusal(ea, access, Refusal::Segment).into()), None);
    };
    let Some(sdr1) = sup.partition.sdr1() else {
        return (Err(PpuFault::Unmodelled(NO_LOADED_PAGE_TABLE)), None);
    };
    let p = page_log2(sup, slbe);
    let Some(hit) = search(sdr1, slbe, ea, p, &pteg) else {
        return (Err(refusal(ea, access, Refusal::NotFound).into()), None);
    };
    (
        entry_translation(ea, access, sup, slbe, p, hit.d1).map_err(PpuFault::from),
        Some(hit),
    )
}

/// The translation of `ea` for `access` through the entry with
/// doubleword 1 `d1`, in the segment of `slbe` with pages of 2^`p` bytes.
fn entry_translation(
    ea: u64,
    access: Access,
    sup: &SupervisorState,
    slbe: &SlbEntry,
    p: u32,
    d1: u64,
) -> Result<Translation, PpuInterrupt> {
    // [PPC-Book3 p:38 s:4.5.3] The N value is the PTE's N ORed with the SLB entry's N.
    // [PPC-Book3 p:45 s:4.10.1] A fetch is not permitted when N is 1 or the PTE's G is 1, and every access takes its Key from Kp in problem state and from Ks otherwise.
    if access == Access::Fetch && (slbe.vsid_flags & SLB_N != 0 || d1 & (PTE_N | PTE_G) != 0) {
        return Err(refusal(ea, access, Refusal::NoExecute));
    }
    let allowed = entry_authority(sup, slbe, d1);
    let refused = match access {
        Access::Load | Access::Fetch => allowed == Authority::None,
        Access::Store => allowed != Authority::ReadWrite,
    };
    if refused {
        return Err(refusal(ea, access, Refusal::Protection));
    }
    Ok(page_translation(ea, p, d1, allowed == Authority::ReadWrite))
}

/// What the entry with doubleword 1 `d1` in the segment of `slbe` allows
/// the thread of `sup`.
fn entry_authority(sup: &SupervisorState, slbe: &SlbEntry, d1: u64) -> Authority {
    let key_bit = if sup.problem_state() { SLB_KP } else { SLB_KS };
    authority(slbe.vsid_flags & key_bit != 0, d1 & PTE_PP)
}

/// The base 2 logarithm of the page size in the segment of `slbe`.
fn page_log2(sup: &SupervisorState, slbe: &SlbEntry) -> u32 {
    if slbe.vsid_flags & SLB_L != 0 {
        sup.partition
            .large_page_log2(slbe.vsid_flags & PPE_SLB_LP != 0)
    } else {
        SMALL_PAGE_LOG2
    }
}

/// The translation of the page of 2^`p` bytes that holds `ea`, through
/// the entry with doubleword 1 `d1`.
fn page_translation(ea: u64, p: u32, d1: u64, writable: bool) -> Translation {
    // [PPC-Book3 p:38 s:4.5.3] RA is RPN bits 0:61-p followed by EA bits 64-p:63.
    // [CBE-Handbook p:79 s:4.2.1] Table 4-1: the PPE does not implement RA bits 2:21 and treats them as 0.
    let page_mask = (1u64 << p) - 1;
    // [CBE-Handbook p:90 s:4.2.6.7] Table 4-4: the PPE implements each cacheable WIMG setting as 0010, so a cacheable access is nonguarded.
    let inhibited = d1 & PTE_I != 0;
    Translation {
        ea: ea & !page_mask,
        ra: d1 & PPE_PTE_RPN & !page_mask,
        len: 1 << p,
        writable,
        inhibited,
        guarded: inhibited && d1 & PTE_G != 0,
        changed: d1 & PTE_C != 0,
    }
}

/// The translation of the page at `ea` when its entry lets the thread of
/// `sup` neither load nor store there, or `None` for any other page.
///
/// [`translate_entry`] refuses every data access to such a page. CellGov
/// uses the result only to order the interrupts of a load or a store that
/// the page refuses. `pteg` reads the groups as [`translate_entry`] reads
/// them, and the function writes no entry.
///
/// [PPC-Book3 p:45 s:4.10.1] Figure 30: with key 1, PP 00 permits no access.
pub fn no_access_page(
    ea: u64,
    sup: &SupervisorState,
    pteg: impl Fn(u64, PtegHalf) -> Option<[u8; PTEG_HALF_BYTES]>,
) -> Option<Translation> {
    if sup.msr & MSR_DR == 0 {
        return None;
    }
    let slbe = segment(sup, ea)?;
    let p = page_log2(sup, slbe);
    let hit = search(sup.partition.sdr1()?, slbe, ea, p, &pteg)?;
    (entry_authority(sup, slbe, hit.d1) == Authority::None)
        .then(|| page_translation(ea, p, hit.d1, false))
}

/// The first PTE that translates `ea` in `slbe`, with pages of 2^`p` bytes.
///
/// [PPC-Book3 p:38 s:4.5.3] The primary hash XORs VPN bits 13:51 with the low-order 28-p bits of the VPN; the secondary hash is its one's complement. A PTEG's real address is HTABORG, the hash's bits 0:27 masked by HTABSIZE ORed into HTABORG's low-order bits, the hash's bits 28:38, and seven 0 bits.
/// [PPC-Book3 p:38 s:4.5.3] A PTE matches when H names its group, V = 1, AVPN bits 0:51+q equal VA bits 0:51+q with q = min(5, 28-p), and L equals the SLB entry's L.
/// [CBE-Handbook p:88 s:4.2.6.5] The PPE also requires PTE\[LP\] = SLBE\[LP\] when PTE\[L\] = 1; when several entries match and differ outside SW, H, AC, R and C, the translation is undefined.
///
/// When several entries match, the search takes the first in the PPE's
/// order: the primary group before the secondary, and in each group the
/// even slots before the odd. Entries that match may differ in R and C,
/// so the order decides the change bit the translation gives.
/// [CBE-Handbook p:87 s:4.2.6.4] The PPE searches PTEs 0, 2, 4 and 6 of a group before PTEs 1, 3, 5 and 7.
/// [PPC-Book3 p:38 s:4.5.3] Entries that match may differ in SW, H, AC, R and C, and one of them gives the translation and takes the R and C update.
fn search(
    sdr1: u64,
    slbe: &SlbEntry,
    ea: u64,
    p: u32,
    pteg: &impl Fn(u64, PtegHalf) -> Option<[u8; PTEG_HALF_BYTES]>,
) -> Option<EntryHit> {
    let vsid = slbe.vsid_flags >> 12;
    let offset = ea & ((1u64 << SEGMENT_LOG2) - 1);
    let hash_mask = (1u64 << HASH_BITS) - 1;
    let primary = (vsid ^ (offset >> p)) & hash_mask;
    let size_mask = (1u64 << (sdr1 & SDR1_HTABSIZE)) - 1;
    let index_low = (1u64 << HASH_INDEX_MIN_BITS) - 1;
    let pteg_shift = PTEG_BYTES.trailing_zeros();

    // VA bits 0:56, the AVPN's span, as doubleword 0 holds them.
    let va = (u128::from(vsid) << SEGMENT_LOG2) | u128::from(offset);
    let want = ((va >> 23) as u64) << 7;
    let q = 5.min(28 - p);
    let compare = PPE_PTE_AVPN & (!0u64 << (12 - q));
    let large = slbe.vsid_flags & SLB_L != 0;
    let lp = slbe.vsid_flags & PPE_SLB_LP != 0;

    for (secondary, hash) in [(false, primary), (true, !primary & hash_mask)] {
        let addr = (sdr1 & SDR1_HTABORG)
            | (((hash >> HASH_INDEX_MIN_BITS) & size_mask) << (HASH_INDEX_MIN_BITS + pteg_shift))
            | ((hash & index_low) << pteg_shift);
        for half in [PtegHalf::Even, PtegHalf::Odd] {
            let Some(entries) = pteg(addr, half) else {
                continue;
            };
            for (slot, pte) in half
                .slots()
                .into_iter()
                .zip(entries.as_chunks::<PTE_BYTES>().0.iter())
            {
                let d0 = u64::from_be_bytes(pte[..8].try_into().unwrap_or_default());
                let d1 = u64::from_be_bytes(pte[8..].try_into().unwrap_or_default());
                let hit = d0 & PTE_V != 0
                    && (d0 & PTE_H != 0) == secondary
                    && (d0 & PTE_L != 0) == large
                    && (!large || (d1 & PPE_PTE_LP != 0) == lp)
                    && (d0 ^ want) & compare == 0;
                if hit {
                    let addr = addr + (slot * PTE_BYTES) as u64;
                    return Some(EntryHit { addr, d1 });
                }
            }
        }
    }
    None
}

/// The bytes of one half of a page table entry group: its four entries,
/// in slot order.
pub const PTEG_HALF_BYTES: usize = PTEG_BYTES / 2;

/// One half of a page table entry group, as the table search requests it.
///
/// [CBE-Handbook p:87 s:4.2.6.4] The L2 gives the search a 64-byte half of a group: PTEs 0, 2, 4 and 6, or PTEs 1, 3, 5 and 7. The search requests the odd half only when the even half holds no match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PtegHalf {
    /// Entries 0, 2, 4 and 6.
    Even,
    /// Entries 1, 3, 5 and 7.
    Odd,
}

impl PtegHalf {
    /// The slots of the half's entries in the group, in order.
    pub fn slots(self) -> [usize; 4] {
        match self {
            Self::Even => [0, 2, 4, 6],
            Self::Odd => [1, 3, 5, 7],
        }
    }

    /// The half's entries of `group`, in slot order.
    #[cfg(test)]
    pub(crate) fn of(self, group: &[u8; PTEG_BYTES]) -> [u8; PTEG_HALF_BYTES] {
        let mut half = [0; PTEG_HALF_BYTES];
        for (out, slot) in half
            .as_chunks_mut::<PTE_BYTES>()
            .0
            .iter_mut()
            .zip(self.slots())
        {
            out.copy_from_slice(&group[slot * PTE_BYTES..(slot + 1) * PTE_BYTES]);
        }
        half
    }
}

/// The half reader of [`translate_entry`] over `pteg`, which reads whole
/// groups.
#[cfg(test)]
pub(crate) fn whole_groups(
    pteg: impl Fn(u64) -> Option<[u8; PTEG_BYTES]>,
) -> impl Fn(u64, PtegHalf) -> Option<[u8; PTEG_HALF_BYTES]> {
    move |addr, half| pteg(addr).map(|group| half.of(&group))
}
