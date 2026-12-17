//! The costs of a load or store whose bytes cross a 32-byte L1 sector.

/// The bytes of one L1 data-cache sector.
///
/// [CBE-Handbook p:730 s:A.1.3.2] the L1 data cache is physically
/// implemented with 32-byte sectors.
pub const PPU_L1_SECTOR_BYTES: u64 = 32;

/// The cycles an `ld` across an L1 sector costs.
///
/// The cost applies when each word half of the load stays inside one
/// sector. An `ldx` or `ldbrx` adds
/// [`PPU_SECTOR_CROSS_INDEXED_LOAD_CYCLES`] to it, and an `ldu` adds
/// [`PPU_SECTOR_CROSS_LDU_CYCLES`]; an `ldux` adds nothing. It delays the
/// load's result and the issue of the instructions after it.
/// [CBE-Handbook p:730 s:A.1.3.2] the pipeline is flushed when such a
/// load reaches EX7. The load is then refetched and split into microcode.
///
/// In the `ppu_issue_line_cross` capture, a warm chase of `ld` at offset
/// 92 or 124 of a node takes 54 cycles per iteration. At offset 112 or 116
/// it takes 8. The cost is the same whether or not the second sector is
/// in the next line. The replay of that chase through the issue model
/// takes the console's 54 cycles at this cost.
pub const PPU_SECTOR_CROSS_LOAD_CYCLES: u64 = 49;

/// The cycles an `ldx` across an L1 sector adds to the split of an `ld` at
/// the same sector offset.
///
/// [CBE-Handbook p:730] and [CBE-Handbook p:731] Table A-5 gives `ldx` 1
/// microword more than `ld`, split by word or by byte. The table gives
/// `ldux` the same count as `ldx`, but the console does not charge it.
///
/// In the `ppu_issue_sector_cross_load_forms` capture, a warm chase of
/// `ldx` takes 2 cycles per iteration more than the same chase of `ld`:
/// - at sector offset 28, 56 against 54, in nodes of one line or of two;
/// - at sector offset 25 or 29, 70 against 68.
///
/// In the `ppu_issue_sector_cross_ldux` capture, a warm chase of `ldux`
/// takes 2 cycles per iteration less than the same chase of `ldx`, at
/// sector offsets 28, 25 and 29. At 28 and 25, each chase of `ldux` takes
/// as many cycles as the chase of `ld` at the same offset that also ends
/// in an `mr` in the `ppu_issue_sector_cross_load_forms` capture. That
/// capture has no such chase at 29; the `ppu_issue_sector_cross_ldu_offsets`
/// capture's chase of `ld; mr` at 29 takes 70, as the `ldux` chase does.
///
/// The replay of each chase through the issue model takes the console's
/// cycles at this cost.
pub const PPU_SECTOR_CROSS_INDEXED_LOAD_CYCLES: u64 = 2;

/// The cycles an `ldu` across an L1 sector adds to the split of an `ld` at
/// the same sector offset.
///
/// [CBE-Handbook p:730] and [CBE-Handbook p:731] Table A-5 gives `ldu` 3
/// more microwords than `ld`, split by word or by byte. The console
/// charges 2 cycles for them, as it charges an `ldx` for its 1 more
/// microword.
///
/// A warm chase of `ldu; mr` takes 2 cycles per iteration more than the
/// same chase of `ld; mr`:
/// - `ppu_issue_sector_cross_load_forms`: 58 against 56 at sector offset
///   28, and 72 against 70 at 25;
/// - `ppu_issue_sector_cross_ldu_offsets`: 72 against 70 at 26, 27, 29,
///   30 and 31.
///
/// The replay of each chase takes the console's cycles at this cost.
pub const PPU_SECTOR_CROSS_LDU_CYCLES: u64 = 2;

/// The cycles a doubleword integer load across an L1 sector adds to its
/// word split when one of its word halves also crosses the sector, or
/// when the load is an `ldbrx`.
///
/// [CBE-Handbook p:730 s:A.1.3.2] when a word of the split load still
/// crosses, the load is flushed again and tried at byte granularity.
/// [CBE-Handbook p:731] Table A-5 gives `ldbrx` the microword count of an
/// `ldx` split by byte.
///
/// In the `ppu_issue_sector_cross_load_forms` capture, a warm chase of
/// `ld` takes 54 cycles per iteration at sector offset 28, and 68 at sector
/// offset 25 or 29. A chase of `ldx` takes 56 and 70. In the
/// `ppu_issue_sector_cross_ldbrx` capture, a chase of `ldbrx` takes 70
/// cycles per iteration at sector offset 28 as well as at 25, 26, 29 and
/// 31. The replay of each chase through the issue model takes the
/// console's cycles at this cost.
pub const PPU_SECTOR_CROSS_BYTE_RETRY_CYCLES: u64 = 14;

/// The cycles an integer load across an L1 sector that misses the L1
/// holds the instructions after it, past the cycle its data arrives.
///
/// [CBE-Handbook p:730 s:A.1.3.2] the microcode splits such a load and
/// merges the parts into one register. [CBE-Handbook p:319 s:10.7.2.1]
/// an instruction that depends on a load that missed the L1 is flushed
/// with all younger instructions. Dispatch then stalls until the data is
/// in the L1. So the merge holds the instructions after the load until
/// the data arrives, and their refetch adds these cycles.
///
/// In the `ppu_issue_touch_set_split` capture, an `ld` across a sector
/// of a line the L2 holds costs 121 cycles per iteration more than an
/// `ld` in one sector of that line. The model's split and L2 load-use
/// cycles give 89 of them.
pub const PPU_SECTOR_CROSS_MISS_REFETCH_CYCLES: u64 = 32;

/// The cycles a word integer load across an L1 sector costs.
///
/// The cost delays the load's result and the issue of the instructions
/// after it.
///
/// In the `ppu_issue_sector_cross` capture, a warm chase of `lwzx` at
/// sector offset 29, 30 or 31 takes 62 cycles per iteration, whether or
/// not a halfword of the split crosses. The replay of that chase through
/// the issue model takes the console's 62 cycles at this cost.
pub const PPU_SECTOR_CROSS_WORD_LOAD_CYCLES: u64 = 57;

/// The cycles a halfword integer load across an L1 sector costs.
///
/// The cost delays the load's result and the issue of the instructions
/// after it.
///
/// In the `ppu_issue_sector_cross` capture, a warm chase of
/// `lhzx; add` at sector offset 31 takes 58 cycles per iteration. The
/// replay of that chase through the issue model takes the console's 58
/// cycles at this cost.
pub const PPU_SECTOR_CROSS_HALFWORD_LOAD_CYCLES: u64 = 51;

/// The cycles an `std` across an L1 sector costs.
///
/// The cost applies when each word half of the store stays inside one
/// sector. An `stdx` or `stdbrx` adds
/// [`PPU_SECTOR_CROSS_INDEXED_STORE_CYCLES`] to it; an `stdux` does not.
/// It delays the issue of the instructions after the store.
/// [CBE-Handbook p:730 s:A.1.3.2] the PPE flushes and refetches such a
/// store and splits it into microcode, as it does a load.
///
/// In the `ppu_issue_sector_cross_store_dforms` capture, a loop of one
/// `std` at sector offset 28 takes 48.0 cycles per iteration at its
/// fastest. CellGov's loop of the same `std` takes 48.0 at this cost. In
/// the `ppu_issue_page_cross_store` capture, an `std` at sector offset 28
/// between two `sync`s adds 51.7 cycles over an aligned `stw`. That `std`
/// also crosses a line and a page.
pub const PPU_SECTOR_CROSS_STORE_CYCLES: u64 = 47;

/// The cycles an `stdx` across an L1 sector adds to the split of an `std`
/// at the same sector offset.
///
/// [CBE-Handbook p:731] Table A-5 gives `std` 6 microwords by word and 18
/// by byte, and `stdx` only 18 by byte. No count in those rows gives the 2
/// cycles. Read literally, they split every `stdx` by byte, which the
/// capture below contradicts at sector offset 28. So the cost rests on
/// that capture alone.
///
/// In the `ppu_issue_sector_cross_store_dforms` capture, a loop of one
/// `stdx` takes 2 cycles per iteration more than the same loop of `std`:
/// - at sector offset 28, 50.0 against 48.0;
/// - at sector offset 25 or 29, 60.0 against 58.0.
///
/// In the same capture, a loop of `stdux; subf` takes 4 cycles an
/// iteration more than the loop of `std`, at sector offsets 28 and 25.
/// The `subf` reads the base the `stdux` updates, so the capture cannot
/// part the store's issue from the update's latency. The model charges an
/// `stdux` no X-form cost, and the `subf`'s wait for the base gives the 4
/// cycles. The replay of each loop through the issue model takes the
/// console's cycles at this cost.
pub const PPU_SECTOR_CROSS_INDEXED_STORE_CYCLES: u64 = 2;

/// The cycles a doubleword integer store across an L1 sector adds to
/// [`PPU_SECTOR_CROSS_STORE_CYCLES`] when the microcode splits it by byte.
///
/// The microcode splits a store by byte in these cases:
///
/// - A word half of the store crosses the sector too.
/// - The store is an `stdbrx`.
///
/// [CBE-Handbook p:730 s:A.1.3.2] when a word of the split still
/// crosses, the PPE flushes the store again and tries it at byte
/// granularity. [CBE-Handbook p:731] Table A-5 gives `stdbrx` the
/// microword count of a `std` split by byte.
///
/// In the `ppu_issue_sector_cross_store_dforms` capture, a loop of one
/// `std` at sector offset 25 or 29 takes 58.0 cycles per iteration at its
/// fastest. In the `ppu_issue_sector_cross_store_width` capture, a loop of
/// one `stdx` at sector offset 25, 26, 29 or 31 takes 60.0, as does an
/// `stdbrx` at sector offset 28. CellGov's loops of the same stores take
/// the console's cycles at this cost.
pub const PPU_SECTOR_CROSS_STORE_BYTE_RETRY_CYCLES: u64 = 10;

/// The cycles an `stdu` across an L1 sector adds to the split of an
/// `std` at the same offset.
///
/// [CBE-Handbook p:731] Table A-5 gives `stdu` 3 more microwords than
/// `std`, split by word or by byte. It gives `stdux` the count of `std`.
///
/// In the `ppu_issue_sector_cross_stdu` capture, a loop of
/// `stdu; addi` takes 56.0 cycles per iteration at its fastest at sector
/// offset 28. At sector offset 25, 29, 30 or 31 it takes 66.0. The
/// `ppu_issue_sector_cross_store_dforms` capture gives the same cycles at
/// sector offsets 28 and 25. CellGov's loops of the same stores take 56.0
/// and 66.0 at this cost.
pub const PPU_SECTOR_CROSS_STDU_CYCLES: u64 = 4;

/// The cycles an `stdux` across an L1 sector adds to the split of an
/// `std` at the same offset.
///
/// [CBE-Handbook p:731] Table A-5 gives `stdux` the microword count of
/// `std`.
///
/// In the `ppu_issue_sector_cross_store_forms` capture, a loop of
/// `stdux; subf` takes 52.0 cycles per iteration at its fastest at sector
/// offset 28, and 62.0 at sector offset 25. In the
/// `ppu_issue_sector_cross_store_forms_offsets` capture, the loop takes 62.0
/// at sector offsets 26, 27, 29, 30 and 31 as well. CellGov's loops of the
/// same words take the console's cycles at this cost, because the `subf`
/// reaches the next store's address
/// [`PPU_ADDRESS_USE_EXTRA_CYCLES`](super::PPU_ADDRESS_USE_EXTRA_CYCLES) after
/// its latency.
pub const PPU_SECTOR_CROSS_STDUX_CYCLES: u64 = 0;

/// The cycles an `stwu` across an L1 sector adds to the split of an
/// `stwx` at the same offset.
///
/// An `sthu` or `stfdu` adds no cycles to the split of its X-form.
/// [CBE-Handbook p:732] Table A-5 gives `stwu` 11 microwords and `stwux`
/// 10. It gives `sthu` 7, as `sthux`. [CBE-Handbook p:731] gives `stfdu`
/// 5, as `stfdux`.
///
/// In the `ppu_issue_sector_cross_store_dforms` capture, these loops take
/// these cycles per iteration at their fastest:
/// - `stwu; addi` at sector offset 29: 58.0;
/// - `sthu; addi` at sector offset 31: 54.0;
/// - `stfdu; addi` at sector offset 28: 54.0.
///
/// CellGov's loops of the same words take the console's cycles at this
/// cost.
pub const PPU_SECTOR_CROSS_STWU_CYCLES: u64 = 2;

/// The cycles after the end of the split of an `stwu` across an L1 sector,
/// which includes [`PPU_SECTOR_CROSS_STWU_CYCLES`], before a later load or
/// store can use the register the `stwu` updates as an address. An
/// instruction that reads the register as data does not wait for them.
///
/// In the `ppu_issue_sector_cross_stwu_follow` capture, these loops take
/// these cycles per iteration at their fastest, at sector offsets 29 to 31:
/// - eight `stwu v,128(p)` or `stwu v,-128(p)`, each with an `addi` of
///   another register after it, 56.0 per store, where eight `stwx` with the
///   same `addi` take 52.25, and `stwu` and `addi` take 5.0 away from a
///   sector;
/// - `stwu v,d(p); addi p,p,-d` at offsets 30 and 31, 58.0, as at 29 in the
///   `ppu_issue_sector_cross_store_dforms` capture.
///
/// With the `addi` between them, a cost of 3 puts the next `stwu` 2 cycles
/// behind the cost of `PPU_SECTOR_CROSS_STWU_CYCLES` alone.
pub const PPU_SECTOR_CROSS_STWU_ADDRESS_CYCLES: u64 = 3;

/// The cycles an `stwux` across an L1 sector adds to the split of an
/// `stwx` at the same offset.
///
/// [CBE-Handbook p:732] Table A-5 gives `stwux` and `stwbrx` 10
/// microwords each, so the count does not account for the cost.
///
/// In the `ppu_issue_sector_cross_store_forms` capture, a loop of
/// `stwux; subf` at sector offset 29 takes 58.0 cycles per iteration at its
/// fastest, and a loop of one `stwbrx` takes 52.0. CellGov's loop of the
/// same `stwux` takes 58.0 at this cost. In the
/// `ppu_issue_sector_cross_store_forms_offsets` capture, the loop takes 58.0
/// at sector offsets 30 and 31 as well.
pub const PPU_SECTOR_CROSS_STWUX_CYCLES: u64 = 2;

/// The cycles an `sthux` across an L1 sector adds to the split of an
/// `sthx` at the same offset.
///
/// [CBE-Handbook p:732] Table A-5 gives `sthux` 1 microword more than
/// `sthx`.
///
/// In the `ppu_issue_sector_cross_store_forms` capture, a loop of
/// `sthux; subf` at sector offset 31 takes 54.0 cycles per iteration at its
/// fastest, and a loop of one `sthbrx` takes 50.0. CellGov's loop of the
/// same `sthux` takes 54.0 at this cost.
pub const PPU_SECTOR_CROSS_STHUX_CYCLES: u64 = 0;

/// The cycles an `stfdux` across an L1 sector adds to the split of an
/// `stfdx` at the same offset.
///
/// [CBE-Handbook p:731] Table A-5 gives `stfdux` and `stfdx` 5
/// microwords each.
///
/// In the `ppu_issue_sector_cross_store_forms` capture, a loop of
/// `stfdux; subf` at sector offset 28 takes 54.0 cycles per iteration at
/// its fastest. CellGov's loop of the same words takes 54.0 at this cost.
pub const PPU_SECTOR_CROSS_STFDUX_CYCLES: u64 = 0;

/// The cycles a word integer store across an L1 sector costs.
///
/// The cost delays the issue of the instructions after the store.
///
/// In the `ppu_issue_sector_cross_store_width` capture, a loop of one
/// `stwx` at sector offset 29, 30 or 31 takes 52.0 cycles per iteration
/// at its fastest, whether or not a halfword of the split crosses.
/// CellGov's loops of the same stores take 52.0 at this cost.
pub const PPU_SECTOR_CROSS_WORD_STORE_CYCLES: u64 = 51;

/// The cycles a halfword integer store across an L1 sector costs.
///
/// The cost delays the issue of the instructions after the store.
///
/// In the `ppu_issue_sector_cross_store_width` capture, a loop of one
/// `sthx` at sector offset 31 takes 50.0 cycles per iteration at its
/// fastest. CellGov's loop of the same store takes 50.0 at this cost.
pub const PPU_SECTOR_CROSS_HALFWORD_STORE_CYCLES: u64 = 49;

/// The cycles a word-aligned floating-point doubleword store across an L1
/// sector costs.
///
/// The cost delays the issue of the instructions after the store.
/// [CBE-Handbook p:730 s:A.1.3.2] the microcode handles a floating-point
/// doubleword store whose address is word-aligned but not
/// doubleword-aligned.
///
/// In the `ppu_issue_sector_cross_store_width` capture, a loop of one
/// `stfdx` at sector offset 28 takes 50.0 cycles per iteration at its
/// fastest. CellGov's loop of the same store takes 50.0 at this cost.
pub const PPU_SECTOR_CROSS_FLOAT_STORE_CYCLES: u64 = 49;
