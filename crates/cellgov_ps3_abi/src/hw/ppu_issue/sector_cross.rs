//! The costs of a load or store whose bytes cross a 32-byte L1 sector.
//!
//! Facts: `docs/reference/facts/hw/ppu_storage.md`, section `L1 sectors`.

/// The bytes of one L1 data-cache sector.
///
/// [CBE-Handbook p:730 s:A.1.3.2] the L1 data cache is built from
/// sectors of 32 bytes.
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
/// The value comes from the `ppu_issue_line_cross` capture.
pub const PPU_SECTOR_CROSS_LOAD_CYCLES: u64 = 49;

/// The cycles an `ldx` across an L1 sector adds to the split of an `ld` at
/// the same sector offset.
///
/// [CBE-Handbook p:730] and [CBE-Handbook p:731] Table A-5 gives `ldx` 1
/// microword more than `ld`, split by word or by byte. The table gives
/// `ldux` the same count as `ldx`, but the console does not charge it.
///
/// The value comes from the `ppu_issue_sector_cross_load_forms` and
/// `ppu_issue_sector_cross_ldux` captures.
pub const PPU_SECTOR_CROSS_INDEXED_LOAD_CYCLES: u64 = 2;

/// The cycles an `ldu` across an L1 sector adds to the split of an `ld` at
/// the same sector offset.
///
/// [CBE-Handbook p:730] and [CBE-Handbook p:731] Table A-5 gives `ldu` 3
/// more microwords than `ld`, split by word or by byte. The console
/// charges 2 cycles for them, as it charges an `ldx` for its 1 more
/// microword.
///
/// The value comes from the `ppu_issue_sector_cross_load_forms` and
/// `ppu_issue_sector_cross_ldu_offsets` captures.
pub const PPU_SECTOR_CROSS_LDU_CYCLES: u64 = 2;

/// The cycles a doubleword integer load across an L1 sector adds to its
/// word split when one of its word halves also crosses the sector, or
/// when the load is an `ldbrx`.
///
/// [CBE-Handbook p:730 s:A.1.3.2] when a word of the split load still
/// crosses, the load is flushed again and tried at byte granularity.
///
/// The value comes from the `ppu_issue_sector_cross_load_forms` and
/// `ppu_issue_sector_cross_ldbrx` captures.
pub const PPU_SECTOR_CROSS_BYTE_RETRY_CYCLES: u64 = 14;

/// The cycles an integer load across an L1 sector that misses the L1
/// holds the instructions after it, past the cycle its data arrives.
///
/// The microcode merge holds the instructions after the load until the
/// data arrives, and their refetch adds these cycles.
/// [CBE-Handbook p:319 s:10.7.2.1] an instruction that depends on a load
/// that missed the L1 is flushed with all younger instructions.
///
/// The value comes from the `ppu_issue_touch_set_split` capture.
pub const PPU_SECTOR_CROSS_MISS_REFETCH_CYCLES: u64 = 32;

/// The cycles a word integer load across an L1 sector costs.
///
/// The cost delays the load's result and the issue of the instructions
/// after it. The value comes from the `ppu_issue_sector_cross` capture.
pub const PPU_SECTOR_CROSS_WORD_LOAD_CYCLES: u64 = 57;

/// The cycles a halfword integer load across an L1 sector costs.
///
/// The cost delays the load's result and the issue of the instructions
/// after it. The value comes from the `ppu_issue_sector_cross` capture.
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
/// The value comes from the `ppu_issue_sector_cross_store_dforms`
/// capture.
pub const PPU_SECTOR_CROSS_STORE_CYCLES: u64 = 47;

/// The cycles an `stdx` across an L1 sector adds to the split of an `std`
/// at the same sector offset.
///
/// [CBE-Handbook p:731] Table A-5 gives `stdx` a microword count by byte
/// only, and the console contradicts a split by byte at sector offset 28.
/// No microword count of the table gives the 2 cycles. The value rests on
/// the `ppu_issue_sector_cross_store_dforms` capture alone. An `stdux`
/// takes no X-form cost.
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
/// granularity.
///
/// The value comes from the `ppu_issue_sector_cross_store_dforms` and
/// `ppu_issue_sector_cross_store_width` captures.
pub const PPU_SECTOR_CROSS_STORE_BYTE_RETRY_CYCLES: u64 = 10;

/// The cycles an `stdu` across an L1 sector adds to the split of an
/// `std` at the same offset.
///
/// [CBE-Handbook p:731] Table A-5 gives `stdu` 3 more microwords than
/// `std`, split by word or by byte.
///
/// The value comes from the `ppu_issue_sector_cross_stdu` capture.
pub const PPU_SECTOR_CROSS_STDU_CYCLES: u64 = 4;

/// The cycles an `stdux` across an L1 sector adds to the split of an
/// `std` at the same offset.
///
/// [CBE-Handbook p:731] Table A-5 gives `stdux` the microword count of
/// `std`.
///
/// The value comes from the `ppu_issue_sector_cross_store_forms` capture.
/// The capture's `subf` reaches the next store's address
/// [`PPU_ADDRESS_USE_EXTRA_CYCLES`](super::PPU_ADDRESS_USE_EXTRA_CYCLES)
/// after its latency.
pub const PPU_SECTOR_CROSS_STDUX_CYCLES: u64 = 0;

/// The cycles an `stwu` across an L1 sector adds to the split of an
/// `stwx` at the same offset.
///
/// An `sthu` or `stfdu` adds no cycles to the split of its X-form.
/// [CBE-Handbook p:732] Table A-5 gives `stwu` 11 microwords and `stwux`
/// 10. It gives `sthu` 7, as `sthux`. [CBE-Handbook p:731] gives `stfdu`
/// 5, as `stfdux`.
///
/// The value comes from the `ppu_issue_sector_cross_store_dforms` capture.
pub const PPU_SECTOR_CROSS_STWU_CYCLES: u64 = 2;

/// The cycles after the end of the split of an `stwu` across an L1 sector,
/// which includes [`PPU_SECTOR_CROSS_STWU_CYCLES`], before a later load or
/// store can use the register the `stwu` updates as an address. An
/// instruction that reads the register as data does not wait for them.
///
/// The value comes from the `ppu_issue_sector_cross_stwu_follow` capture.
pub const PPU_SECTOR_CROSS_STWU_ADDRESS_CYCLES: u64 = 3;

/// The cycles an `stwux` across an L1 sector adds to the split of an
/// `stwx` at the same offset.
///
/// [CBE-Handbook p:732] Table A-5 gives `stwux` and `stwbrx` 10
/// microwords each, so the count does not account for the cost.
///
/// The value comes from the `ppu_issue_sector_cross_store_forms` capture.
pub const PPU_SECTOR_CROSS_STWUX_CYCLES: u64 = 2;

/// The cycles an `sthux` across an L1 sector adds to the split of an
/// `sthx` at the same offset.
///
/// [CBE-Handbook p:732] Table A-5 gives `sthux` 1 microword more than
/// `sthx`.
///
/// The value comes from the `ppu_issue_sector_cross_store_forms` capture.
pub const PPU_SECTOR_CROSS_STHUX_CYCLES: u64 = 0;

/// The cycles an `stfdux` across an L1 sector adds to the split of an
/// `stfdx` at the same offset.
///
/// [CBE-Handbook p:731] Table A-5 gives `stfdux` and `stfdx` 5
/// microwords each.
///
/// The value comes from the `ppu_issue_sector_cross_store_forms` capture.
pub const PPU_SECTOR_CROSS_STFDUX_CYCLES: u64 = 0;

/// The cycles a word integer store across an L1 sector costs.
///
/// The cost delays the issue of the instructions after the store. The
/// value comes from the `ppu_issue_sector_cross_store_width` capture.
pub const PPU_SECTOR_CROSS_WORD_STORE_CYCLES: u64 = 51;

/// The cycles a halfword integer store across an L1 sector costs.
///
/// The cost delays the issue of the instructions after the store. The
/// value comes from the `ppu_issue_sector_cross_store_width` capture.
pub const PPU_SECTOR_CROSS_HALFWORD_STORE_CYCLES: u64 = 49;

/// The cycles a word-aligned floating-point doubleword store across an L1
/// sector costs.
///
/// The cost delays the issue of the instructions after the store.
/// [CBE-Handbook p:730 s:A.1.3.2] the microcode handles a floating-point
/// doubleword store whose address is word-aligned but not
/// doubleword-aligned.
///
/// The value comes from the `ppu_issue_sector_cross_store_width` capture.
pub const PPU_SECTOR_CROSS_FLOAT_STORE_CYCLES: u64 = 49;
