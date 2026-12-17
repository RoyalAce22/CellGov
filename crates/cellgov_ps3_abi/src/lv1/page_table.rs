//! LV1 hashed page table calls:
//! - the checks and outputs of `read_htab_entries` (hypercall 95);
//! - the checks of `write_htab_entry` (hypercall 1), and the entry that
//!   it stores;
//! - the checks of `invalidate_htab_entries` (hypercall 3), and the
//!   entries that it clears;
//! - the mapping that `map_htab` (hypercall 122) gives the partition;
//! - the SDR1 and HID6\[LB\] values that a selection of a virtual
//!   address space loads.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! The handlers find the address space from r3 in the same way:
//! - A vas id of 0 names the address space of the PPE object that the
//!   calling thread's lv1 context names [OFW-4.93 lv1 a:0x2D1C90]. A thread on the
//!   partition's default address space gets [`HTAB_NO_ENTRY_R3`].
//! - Another id that names no address space of the partition gets
//!   [`HTAB_NO_ENTRY_R3`].
//!
//! lv1 keeps the page table at the real address that the address space
//! holds at +72 of its page table object, and it reads and writes the
//! entries there with translation off [OFW-4.93 lv1 a:0x2D17E8] [OFW-4.93 lv1 a:0x2D2F40].

use crate::hw::ppu_interrupt::doubleword_bit;
use crate::hw::ppu_mmu::{
    PTES_PER_PTEG, PTE_BYTES, PTE_G, PTE_H, PTE_I, PTE_L, PTE_PP, PTE_V, SMALL_PAGE_LOG2,
};
use crate::lv1::address_space::HTAB_SIZE_EXP_MIN;
use crate::lv1::status::{zero_extended, LV1_DUPLICATE_ENTRY, LV1_RESOURCE_SHORTAGE};

/// The functions that answer hypercalls 1, 3, 95 and 122 in one
/// firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageTableHandlers {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `write_htab_entry` handler.
    pub write: u32,
    /// The address of the `invalidate_htab_entries` handler.
    pub invalidate: u32,
    /// The address of the `read_htab_entries` handler.
    pub read: u32,
    /// The address of the `map_htab` worker, which the memory call thunk
    /// calls; see [`MAP_HTAB_RESOURCE_SHORTAGE_R3`].
    pub map: u32,
}

/// Each firmware whose lv1 image shows the four functions, ascending.
///
/// The `write`, `invalidate` and `read` addresses are the entries of
/// hypercalls 1, 3 and 95 in the live 4.93 hypercall table
/// ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const PAGE_TABLE_HANDLERS: &[PageTableHandlers] = &[PageTableHandlers {
    firmware: "4.93",
    write: 0x2ED1C0,
    invalidate: 0x2ECDE8,
    read: 0x2ECAF8,
    map: 0x2DDB20,
}];

/// The handlers of the firmware version `firmware`, or `None` when no
/// lv1 image read shows them.
pub fn page_table_handlers(firmware: &str) -> Option<&'static PageTableHandlers> {
    PAGE_TABLE_HANDLERS
        .iter()
        .find(|handlers| handlers.firmware == firmware)
}

/// The r3 of hypercalls 1, 3 and 95 for a vas id that names no address
/// space of the partition: `LV1_NO_ENTRY` (-6), with r3 marked in the
/// high word [OFW-4.93 lv1 a:0x2ED38C] [OFW-4.93 lv1 a:0x2ECFBC-0x2ECFC8]
/// [OFW-4.93 lv1 a:0x2ECCB4].
///
/// As with `allocate_memory`, bit 32 marks r3, bit 33 r4, bit 34 r5 and
/// bit 35 r6.
pub const HTAB_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The number of entries in a page table of 2^`exp` bytes.
///
/// Both handlers load the exponent from +116 of the address space, and
/// divide 2^`exp` by 16, the size of an entry [OFW-4.93 lv1 a:0x2ECD98] [OFW-4.93 lv1 a:0x2ED478].
pub const fn page_table_entries(exp: u64) -> u64 {
    (1 << exp) / PTE_BYTES as u64
}

/// The entries that one `read_htab_entries` call returns, from the
/// index in r4 [OFW-4.93 lv1 a:0x2D17EC].
pub const READ_HTAB_ENTRY_COUNT: u64 = 4;

/// The r3 of `read_htab_entries` when the index in r4 plus
/// [`READ_HTAB_ENTRY_COUNT`] is past the entry count:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r4 marked [OFW-4.93 lv1 a:0x2ECDA0]
/// [OFW-4.93 lv1 a:0x2ECDD4].
///
/// The handler makes no other check on the index: an index that is not a
/// multiple of 4 reads the 4 entries from it.
pub const READ_HTAB_INDEX_R3: u64 = 0x0000_0002_FFFF_FFEF;

/// The r8 of `read_htab_entries`: the low halfword of doubleword 1 of
/// each entry it reads, the first entry in bits 0:15.
///
/// The reader at [OFW-4.93 lv1 a:0x2D1720] puts doubleword 0 of each entry in r4 to r7.
/// Then it shifts r8 left by 16 and ORs in the halfword at +14 of the
/// entry, once for each entry [OFW-4.93 lv1 a:0x2D1800-0x2D1820]. The halfword holds
/// R, C, WIMG, N and PP. r9 and r10 return 0.
pub const fn read_htab_low_halfwords(doubleword1: [u64; READ_HTAB_ENTRY_COUNT as usize]) -> u64 {
    let mut packed = 0;
    let mut index = 0;
    while index < doubleword1.len() {
        packed = (packed << 16) | (doubleword1[index] & 0xFFFF);
        index += 1;
    }
    packed
}

/// The r3 of `write_htab_entry` when the index in r4 is at or past the
/// entry count: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r4 marked
/// [OFW-4.93 lv1 a:0x2ED480] [OFW-4.93 lv1 a:0x2ED654].
///
/// The handler makes its checks in this order, and the first failure is
/// the answer:
/// 1. the address space, [`HTAB_NO_ENTRY_R3`];
/// 2. the index;
/// 3. doubleword 1 in r6, [`WRITE_HTAB_DOUBLEWORD1_R3`];
/// 4. doubleword 0 in r5, [`WRITE_HTAB_DOUBLEWORD0_R3`];
/// 5. the large page size, [`WRITE_HTAB_PAGE_SIZE_R3`] and
///    [`WRITE_HTAB_ALIGNMENT_R3`];
/// 6. a duplicate entry, [`WRITE_HTAB_DUPLICATE_R3`].
pub const WRITE_HTAB_INDEX_R3: u64 = 0x0000_0002_FFFF_FFEF;

/// The r3 of `write_htab_entry` for a doubleword 1 that it refuses: -17,
/// with r6 marked [OFW-4.93 lv1 a:0x2ED640].
///
/// The handler refuses doubleword 1 in these cases:
/// - a 1 in [`WRITE_HTAB_DOUBLEWORD1_RESERVED`] [OFW-4.93 lv1 a:0x2ED488];
/// - a large page entry, L = 1 in doubleword 0, with each bit of
///   [`LARGE_PAGE_FIELD`] set [OFW-4.93 lv1 a:0x2ED498] [OFW-4.93 lv1 a:0x2ED634].
pub const WRITE_HTAB_DOUBLEWORD1_R3: u64 = 0x0000_0008_FFFF_FFEF;

/// The bits of doubleword 1 that `write_htab_entry` refuses: bits 0:1
/// and 52:53.
///
/// The handler rotates doubleword 1 twice under masks, which keeps these
/// four bits, and refuses a nonzero result [OFW-4.93 lv1 a:0x2ED488-0x2ED494].
///
/// [PPC-Book3 p:36 s:4.5.1] Figure 23 leaves doubleword-1 bits 0:1 and 52:53 reserved, around the RPN in bits 2:51.
pub const WRITE_HTAB_DOUBLEWORD1_RESERVED: u64 = 0xC000_0000_0000_0C00;

/// The bits of doubleword 1 that select a large page size: bits 45:51.
///
/// The number of 1 bits from bit 51 up, before the first 0 bit, is the
/// index of the page size in the address space [OFW-4.93 lv1 a:0x2D38D8-0x2D38F4].
pub const LARGE_PAGE_FIELD: u64 = 0x0000_0000_0007_F000;

/// The r3 of `write_htab_entry` for a doubleword 0 with a 1 in
/// [`WRITE_HTAB_DOUBLEWORD0_RESERVED`]: -17, with r5 marked [OFW-4.93 lv1 a:0x2ED620].
///
/// The handler counts the leading zeros of doubleword 0 with its low 7
/// bits cleared, and compares 79 less the count with 65, the value of the
/// function at [OFW-4.93 lv1 a:0x2B9CE8] [OFW-4.93 lv1 a:0x2ED4A8-0x2ED4BC].
pub const WRITE_HTAB_DOUBLEWORD0_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The bits of doubleword 0 that `write_htab_entry` refuses: bits 0:14.
///
/// lv1 counts the leading zeros of doubleword 0 with its low 7 bits
/// cleared. It refuses when the signed word 79 less the count is greater
/// than or equal to 65, so a 1 in bit 14 alone is refused
/// [OFW-4.93 lv1 a:0x2B9CE8] [OFW-4.93 lv1 a:0x2ED4A8-0x2ED4BC].
pub const WRITE_HTAB_DOUBLEWORD0_RESERVED: u64 = 0xFFFE_0000_0000_0000;

/// The r3 of `write_htab_entry` for a large page whose page size index
/// is not below the address space's page size count:
/// `LV1_NO_ENTRY` (-6), with r6 marked.
///
/// The worker at [OFW-4.93 lv1 a:0x2D368C] returns the code 0x00DC817DB6321201
/// [OFW-4.93 lv1 a:0x2D395C], and the handler gives this r3 for it [OFW-4.93 lv1 a:0x2ED5B0].
pub const WRITE_HTAB_PAGE_SIZE_R3: u64 = 0x0000_0008_FFFF_FFFA;

/// The r3 of `write_htab_entry` for a large page whose address, less its
/// large page bits, is not a multiple of the page size:
/// `LV1_ALIGNMENT_ERROR` (-23), with r6 marked.
///
/// The worker returns the code 0x00DC817DB6321202 [OFW-4.93 lv1 a:0x2D393C], and the
/// handler gives this r3 for it [OFW-4.93 lv1 a:0x2ED59C].
pub const WRITE_HTAB_ALIGNMENT_R3: u64 = 0x0000_0008_FFFF_FFE9;

/// The r3 of `write_htab_entry` for a valid entry that duplicates
/// another valid entry: `LV1_DUPLICATE_ENTRY` (-7), zero-extended.
///
/// The writer at [OFW-4.93 lv1 a:0x2D2EC8] returns 4, and the handler gives this r3 for
/// it [OFW-4.93 lv1 a:0x2ED53C]. See [`duplicates`] for the two searches.
pub const WRITE_HTAB_DUPLICATE_R3: u64 = zero_extended(LV1_DUPLICATE_ENTRY);

/// The page size index of a large page entry with doubleword 1
/// `doubleword1`: the number of 1 bits from bit 51 up.
///
/// The caller refuses a [`LARGE_PAGE_FIELD`] with each bit set before
/// this call.
pub const fn large_page_index(doubleword1: u64) -> u32 {
    (doubleword1 >> SMALL_PAGE_LOG2).trailing_ones()
}

/// The large page bits of a page size index `index`: the `index` bits
/// from bit 51 up.
///
/// The worker subtracts them from the page's address before the
/// alignment check, and the writer ORs them into the stored entry
/// [OFW-4.93 lv1 a:0x2D3918] [OFW-4.93 lv1 a:0x2D3120].
pub const fn large_page_bits(index: u32) -> u64 {
    (1 << (SMALL_PAGE_LOG2 + index)) - (1 << SMALL_PAGE_LOG2)
}

/// The bits of doubleword 0 that the duplicate searches ignore: bits
/// 57:60, the software bits.
///
/// The writer clears them from the XOR of the two doublewords [OFW-4.93 lv1 a:0x2D2F58]
/// [OFW-4.93 lv1 a:0x2D2FB8].
pub const DUPLICATE_IGNORED: u64 = 0x78;

/// Whether `existing`, doubleword 0 of an entry that the page table
/// holds, duplicates `new`, a valid doubleword 0 that a write puts in
/// another slot.
///
/// The writer searches two page table entry groups
/// [OFW-4.93 lv1 a:0x2D2F24-0x2D2FC4]:
/// - the group of the written slot, past the slot itself, for an entry
///   equal to `new`;
/// - the other group of the hash, for an entry that differs from `new`
///   only in H.
///
/// `same_group` names the group of the written slot.
pub const fn duplicates(existing: u64, new: u64, same_group: bool) -> bool {
    let differ = (existing ^ new) & !DUPLICATE_IGNORED;
    if same_group {
        differ == 0
    } else {
        differ == PTE_H
    }
}

/// The index of the first entry of the other group of the hash, for the
/// entry index `index` in a page table of 2^`exp` bytes.
///
/// The writer XORs the group index with the group count less 1
/// [OFW-4.93 lv1 a:0x2D2F78-0x2D2F90].
pub const fn other_group(index: u64, exp: u64) -> u64 {
    let groups = page_table_entries(exp) / PTES_PER_PTEG as u64;
    (index & !(PTES_PER_PTEG as u64 - 1)) ^ ((groups - 1) * PTES_PER_PTEG as u64)
}

/// The bits of doubleword 1 that the writer keeps in the stored entry:
/// bits 0:1, 52:56 and 61:63.
///
/// It clears WIMG and the real page number, and replaces them
/// [OFW-4.93 lv1 a:0x2D3104-0x2D312C].
pub const STORED_DOUBLEWORD1_KEPT: u64 = 0xC000_0000_0000_0F87;

/// The M bit of doubleword 1, bit 59: memory coherence.
pub const PTE_M: u64 = doubleword_bit(59);

/// The highest real address for which the writer stores WIMG = 0b0010,
/// [`PTE_M`] alone [OFW-4.93 lv1 a:0x2D3108] [OFW-4.93 lv1 a:0x2D3110].
///
/// For a higher address, the writer stores the WIMG of an I/O range
/// [OFW-4.93 lv1 a:0x2D3178-0x2D32A0]; see [`stored_io_wimg`].
pub const STORED_MEMORY_LIMIT: u64 = 0xFFFF_FFFF;

/// Doubleword 1 that the writer stores for the doubleword 1
/// `doubleword1` of a write, a page at the real address `real`, and the
/// large page bits `large_page_bits`.
///
/// `real` is at or below [`STORED_MEMORY_LIMIT`]. For an invalid entry
/// (V = 0), the writer maps no page and `real` is 0 [OFW-4.93 lv1 a:0x2D3050].
pub const fn stored_doubleword1(doubleword1: u64, real: u64, large_page_bits: u64) -> u64 {
    real | large_page_bits | (doubleword1 & STORED_DOUBLEWORD1_KEPT) | PTE_M
}

/// The bits of a real address that the writer compares with
/// [`STORED_IO_CALLER_G_BLOCK`]: bits 20:35
/// [OFW-4.93 lv1 a:0x2D317C-0x2D3184].
pub const STORED_IO_BLOCK_MASK: u64 = 0x0FFF_F000_0000;

/// The 256 MB block of real addresses whose pages the writer stores with
/// the caller's G [OFW-4.93 lv1 a:0x2D3178-0x2D3190]. The writer compares
/// only the bits of [`STORED_IO_BLOCK_MASK`], so the block repeats every
/// 2^44 bytes.
pub const STORED_IO_CALLER_G_BLOCK: u64 = 0x280_8000_0000;

/// The highest real address for which the writer reads
/// [`STORED_IO_GUARDED_BIT`] [OFW-4.93 lv1 a:0x2D3194-0x2D31A8].
pub const STORED_IO_LOW_LIMIT: u64 = 0x200_003F_FFFF;

/// The bit of a real address at or below [`STORED_IO_LOW_LIMIT`] that
/// makes the writer store I and G [OFW-4.93 lv1 a:0x2D31AC-0x2D31B4].
pub const STORED_IO_GUARDED_BIT: u64 = 0x4_0000;

/// The highest real address above [`STORED_MEMORY_LIMIT`] for which the
/// writer stores I and G whatever the caller's G
/// [OFW-4.93 lv1 a:0x2D31B8-0x2D31C4].
pub const STORED_IO_GUARDED_LIMIT: u64 = 0x1FF_FFFF_FFFF;

/// The WIMG that the writer stores for the doubleword 1 `doubleword1`
/// of a write and a page at the real address `real`, above
/// [`STORED_MEMORY_LIMIT`].
///
/// The writer stores [`PTE_I`] and the caller's [`PTE_G`]
/// [OFW-4.93 lv1 a:0x2D3298-0x2D32A0] for these addresses:
/// - an address in the block [`STORED_IO_CALLER_G_BLOCK`];
/// - an address above [`STORED_IO_GUARDED_LIMIT`] and at or below
///   [`STORED_IO_LOW_LIMIT`], with [`STORED_IO_GUARDED_BIT`] clear.
///
/// For each other address, it stores I and G
/// [OFW-4.93 lv1 a:0x2D31C8-0x2D31D4].
pub const fn stored_io_wimg(doubleword1: u64, real: u64) -> u64 {
    let in_block = real & STORED_IO_BLOCK_MASK == STORED_IO_CALLER_G_BLOCK;
    let in_low_range = real > STORED_IO_GUARDED_LIMIT
        && real <= STORED_IO_LOW_LIMIT
        && real & STORED_IO_GUARDED_BIT == 0;
    if in_block || in_low_range {
        PTE_I | (doubleword1 & PTE_G)
    } else {
        PTE_I | PTE_G
    }
}

/// Doubleword 1 that the writer stores for the doubleword 1
/// `doubleword1` of a write, a page at the real address `real` above
/// [`STORED_MEMORY_LIMIT`], and the large page bits `large_page_bits`.
///
/// The writer keeps the bits of [`STORED_DOUBLEWORD1_KEPT`] and stores
/// the WIMG of [`stored_io_wimg`] [OFW-4.93 lv1 a:0x2D3118-0x2D312C].
pub const fn stored_io_doubleword1(doubleword1: u64, real: u64, large_page_bits: u64) -> u64 {
    real | large_page_bits
        | (doubleword1 & STORED_DOUBLEWORD1_KEPT)
        | stored_io_wimg(doubleword1, real)
}

/// Whether a doubleword 0 is a valid entry. The worker maps the page
/// only for a valid entry [OFW-4.93 lv1 a:0x2D36F0].
pub const fn valid(doubleword0: u64) -> bool {
    doubleword0 & PTE_V != 0
}

/// Whether a doubleword 0 is a large page entry, L = 1 [OFW-4.93 lv1 a:0x2D369C].
pub const fn large(doubleword0: u64) -> bool {
    doubleword0 & PTE_L != 0
}

/// Whether a doubleword 1 maps its page read only: PP = 0b11.
///
/// The writer gives this flag to the translation of the page's region
/// [OFW-4.93 lv1 a:0x2D308C-0x2D30B0].
pub const fn read_only(doubleword1: u64) -> bool {
    doubleword1 & PTE_PP == PTE_PP
}

/// The r3 of `invalidate_htab_entries` for an r4 with a 1 in
/// [`INVALIDATE_HTAB_HIGH_RESERVED`]: -17, with r4 marked
/// [OFW-4.93 lv1 a:0x2ED1AC-0x2ED1B8].
///
/// The handler at [OFW-4.93 lv1 a:0x2ECDE8] makes its checks in this
/// order, and the first failure is the answer:
/// 1. the address space, [`HTAB_NO_ENTRY_R3`];
/// 2. the virtual address bits in r4;
/// 3. the size in r6, [`INVALIDATE_HTAB_SIZE_R3`];
/// 4. the address in r5, [`INVALIDATE_HTAB_ADDRESS_R3`];
/// 5. the page shift in r7, [`INVALIDATE_HTAB_SHIFT_R3`].
///
/// A call that passes each check gets r3 = 0, whatever the worker
/// does [OFW-4.93 lv1 a:0x2ED0EC-0x2ED0F4]. See
/// [`invalidate_primary_group`] for the worker.
pub const INVALIDATE_HTAB_HIGH_R3: u64 = 0x0000_0002_FFFF_FFEF;

/// The bits of r4 that `invalidate_htab_entries` refuses: bits 0:14.
///
/// For a nonzero r4, the handler compares 79 less the leading zero
/// count of r4 with 65, the value of the function at
/// [OFW-4.93 lv1 a:0x2B9CE8] [OFW-4.93 lv1 a:0x2ED198-0x2ED1A8].
pub const INVALIDATE_HTAB_HIGH_RESERVED: u64 = 0xFFFE_0000_0000_0000;

/// The r3 of `invalidate_htab_entries` for a size in r6 that is not a
/// multiple of the page size: -17, with r6 and r7 marked
/// [OFW-4.93 lv1 a:0x2ED0B8-0x2ED0C0] [OFW-4.93 lv1 a:0x2ED184-0x2ED190].
/// See [`invalidate_offset_mask`].
pub const INVALIDATE_HTAB_SIZE_R3: u64 = 0x0000_0018_FFFF_FFEF;

/// The r3 of `invalidate_htab_entries` for an address in r5 that is not
/// a multiple of the page size: -17, with r5 and r7 marked
/// [OFW-4.93 lv1 a:0x2ED0C4-0x2ED0CC] [OFW-4.93 lv1 a:0x2ED170-0x2ED17C].
/// See [`invalidate_offset_mask`].
pub const INVALIDATE_HTAB_ADDRESS_R3: u64 = 0x0000_0014_FFFF_FFEF;

/// The r3 of `invalidate_htab_entries` for a page shift in r7 that is
/// not 12 and not one of the address space's page shifts: -17, with r7
/// marked [OFW-4.93 lv1 a:0x2ED15C-0x2ED168]. See [`invalidate_pages`].
pub const INVALIDATE_HTAB_SHIFT_R3: u64 = 0x0000_0010_FFFF_FFEF;

/// 1 shifted left by the low 7 bits of `amount`, as `sld` gives it.
///
/// [PPC-Book1 p:77 s:3.3.12.2] sld: shift left doubleword; bit 57 of RB selects 64+ -> zero.
const fn sld_one(amount: u64) -> u64 {
    let amount = amount & 0x7F;
    if amount < 64 {
        1 << amount
    } else {
        0
    }
}

/// The mask that the handler checks r5 and r6 against: 2^r7 less 1
/// [OFW-4.93 lv1 a:0x2ED0A8-0x2ED0B4].
///
/// The handler makes this check before the check of r7. An r7 whose low
/// 7 bits are 64 or more therefore gives a mask with each bit set.
pub const fn invalidate_offset_mask(r7: u64) -> u64 {
    sld_one(r7).wrapping_sub(1)
}

/// The pages that `invalidate_htab_entries` searches for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidatePages {
    /// 4 KB pages: an r7 of 12.
    Small,
    /// Large pages of the page size at `index` in the address space's
    /// page shifts.
    Large {
        /// The index of the first page shift equal to r7.
        index: u32,
    },
}

/// The pages of an r7 of `r7` in an address space with `count` page
/// sizes and the page shifts `shifts`, or `None` when r7 fails the
/// check.
///
/// The handler takes an r7 of 12 [OFW-4.93 lv1 a:0x2ED0D0-0x2ED0D4], or an
/// r7 equal to one of the first `count` page shifts
/// [OFW-4.93 lv1 a:0x2ED10C-0x2ED158]. The worker finds the index of the
/// first page shift equal to r7 [OFW-4.93 lv1 a:0x2D1BD4-0x2D1C14].
///
/// Each accepted page shift is above 12; see
/// [`super::address_space::PAGE_SHIFTS`]. So the worker takes the large
/// page path for each r7 other than 12 [OFW-4.93 lv1 a:0x2D1894].
pub const fn invalidate_pages(r7: u64, count: u64, shifts: u64) -> Option<InvalidatePages> {
    if r7 == SMALL_PAGE_LOG2 as u64 {
        return Some(InvalidatePages::Small);
    }
    let mut index = 0;
    while index < count && index < 8 {
        if (shifts >> (56 - 8 * index)) & 0xFF == r7 {
            return Some(InvalidatePages::Large {
                index: index as u32,
            });
        }
        index += 1;
    }
    None
}

/// Doubleword 0 that the worker matches in the primary group, for the
/// page at the address `address` with the virtual address bits `high`
/// above it, and a large page when `large` is set.
///
/// The worker builds it in this form
/// [OFW-4.93 lv1 a:0x2D1910-0x2D192C] [OFW-4.93 lv1 a:0x2D1A1C]
/// [OFW-4.93 lv1 a:0x2D1B94]:
/// - bits 0:15 hold the low 16 bits of `high`;
/// - bits 16:56 hold bits 0:40 of `address`;
/// - V is set, H is clear, and L is `large`.
///
/// For the secondary group, the worker also sets H
/// [OFW-4.93 lv1 a:0x2D1A64].
pub const fn invalidate_match(high: u64, address: u64, large: bool) -> u64 {
    let avpn = (high << 48) | ((address >> 16) & !0x7F);
    avpn | PTE_V | if large { PTE_L } else { 0 }
}

/// The bits of doubleword 0 that the worker ignores: bits 57:60, the
/// software bits.
///
/// The worker clears them from each entry's doubleword 0 before it
/// compares it with [`invalidate_match`]
/// [OFW-4.93 lv1 a:0x2D1A3C-0x2D1A4C].
pub const INVALIDATE_IGNORED: u64 = 0x78;

/// The index of the first entry of the primary group that the worker
/// searches, for the page at the address `address` of 2^`shift` bytes,
/// with the virtual address bits `high` above it, in a page table of
/// 2^`exp` bytes.
///
/// The worker XORs two values and keeps the low bits that index a group
/// [OFW-4.93 lv1 a:0x2D190C-0x2D1954]:
/// - the page's index in its 256 MB segment, `address` shifted right by
///   `shift` and cut to 28 less `shift` bits;
/// - bits 0:51 of the virtual address that [`invalidate_match`] holds,
///   the VSID.
///
/// The worker searches the 8 entries of the primary group, then the 8
/// of the other group of [`other_group`]
/// [OFW-4.93 lv1 a:0x2D1A24-0x2D1AB0]. It clears doubleword 0 of each
/// entry that matches, and continues the search
/// [OFW-4.93 lv1 a:0x2D1B80-0x2D1B90]. It does not change doubleword 1.
/// A large page entry also needs [`invalidate_large_size`].
///
/// The worker searches each page of the range in turn. A page whose end
/// wraps to address 0 adds 1 to `high` for the next page
/// [OFW-4.93 lv1 a:0x2D1AB4-0x2D1AD4]. A size of 0 searches no page
/// [OFW-4.93 lv1 a:0x2D1908].
pub const fn invalidate_primary_group(high: u64, address: u64, shift: u32, exp: u64) -> u64 {
    let group_mask = sld_one(exp.wrapping_sub(7)).wrapping_sub(1);
    let segment_mask = sld_one(28u64.wrapping_sub(shift as u64)).wrapping_sub(1);
    let page = if shift < 64 { address >> shift } else { 0 };
    let vsid = invalidate_match(high, address, false) >> 12;
    let hash = (page & group_mask & segment_mask) ^ (vsid & group_mask);
    hash.wrapping_mul(PTES_PER_PTEG as u64)
}

/// Whether the worker clears a large page entry whose doubleword 0
/// matches, for the doubleword 1 `doubleword1` and the page size index
/// `index` of [`InvalidatePages::Large`].
///
/// The worker finds the lowest 0 bit of [`LARGE_PAGE_FIELD`] in
/// doubleword 1 and compares its distance from bit 51 with `index`
/// [OFW-4.93 lv1 a:0x2D1C24-0x2D1C48]. A field with each bit set gives no
/// 0 bit, and no index matches it.
pub const fn invalidate_large_size(doubleword1: u64, index: u32) -> bool {
    doubleword1 & LARGE_PAGE_FIELD != LARGE_PAGE_FIELD && large_page_index(doubleword1) == index
}

/// The r3 of `map_htab` when lv1 cannot allocate the mapping:
/// `LV1_RESOURCE_SHORTAGE` (-2), zero-extended [OFW-4.93 lv1 a:0x2DDDF0].
///
/// Hypercall 122 reaches lv1's memory call thunk at
/// [OFW-4.93 lv1 a:0x2C89CC], which calls the function that the memory
/// call table holds for the number. The function at
/// [OFW-4.93 lv1 a:0x2C8B90] fills that table at run time. The stub at
/// [OFW-4.93 lv1 a:0x2DDF8C] passes it the 2-entry array at
/// [OFW-4.93 lv1 a:0x362258], which gives 122 the descriptor
/// [OFW-4.93 lv1 a:0x347A48] and so the worker at [OFW-4.93 lv1 a:0x2DDB20].
///
/// The worker takes the vas id in r3, and finds the address space as the
/// other page table calls do: a failure gets [`HTAB_NO_ENTRY_R3`]
/// [OFW-4.93 lv1 a:0x2DDC90]. Then it makes a memory region over the page table
/// [OFW-4.93 lv1 a:0x2DDD94-0x2DDE38]:
/// - The region's logical partition address encodes the page table's
///   size exponent, and takes the value of the partition's region counter
///   [OFW-4.93 lv1 a:0x2CEC78]. `allocate_memory` takes its addresses from the same
///   counter [OFW-4.93 lv1 a:0x2DEA94]; see [`super::memory::region_address`].
/// - r4 gets the address, and r3 gets 0.
///
/// The thunk copies r4 to r10 from its own stack frame
/// [OFW-4.93 lv1 a:0x2C8B14-0x2C8B34]. The worker writes only r4, so r5 to r10 hold data that lv1
/// does not set.
pub const MAP_HTAB_RESOURCE_SHORTAGE_R3: u64 = zero_extended(LV1_RESOURCE_SHORTAGE);

/// SDR1 for a page table at the real address `table` of 2^`exp` bytes:
/// HTABSIZE is `exp` less 18.
///
/// A selection of an address space stores its page table object at +56
/// of the PPE object [OFW-4.93 lv1 a:0x2C51BC], then calls [OFW-4.93 lv1 a:0x2C37E0]. That function
/// loads SDR1 with the address at +72 ORed with the exponent at +100
/// less 18 [OFW-4.93 lv1 a:0x2C3A40-0x2C3A54].
pub const fn select_sdr1(table: u64, exp: u64) -> u64 {
    table | (exp - HTAB_SIZE_EXP_MIN)
}

/// HID6\[LB\], as a 4-bit value with LB bit 0 most significant, for an
/// address space with `count` page sizes and the page shifts `shifts`.
///
/// The function at [OFW-4.93 lv1 a:0x2C37E0] sets LB from the first two page shifts
/// [OFW-4.93 lv1 a:0x2C392C-0x2C3984]:
/// - The first shift sets LB bits 0:1, which size the pages with LP = 0.
/// - The second sets LB bits 2:3, for LP = 1.
/// - Each field is 2 less the shift less 16, divided by 4: '10' for a
///   shift of 16, '01' for 20 and '00' for 24.
/// - A field with no shift is '00'.
pub const fn select_hid6_lb(count: u64, shifts: u64) -> u8 {
    let first = if count > 0 { lb_field(shifts, 0) } else { 0 };
    let second = if count > 1 { lb_field(shifts, 1) } else { 0 };
    (first << 2) | second
}

/// The LB field for page shift `index` of `shifts`.
const fn lb_field(shifts: u64, index: u32) -> u8 {
    let shift = ((shifts >> (56 - 8 * index)) & 0xFF) as i64;
    (2 - ((shift - 16) >> 2)) as u8 & 0b11
}

#[cfg(test)]
#[path = "tests/page_table_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/page_table_io_wimg_tests.rs"]
mod io_wimg_tests;

#[cfg(test)]
#[path = "tests/page_table_invalidate_tests.rs"]
mod invalidate_tests;
