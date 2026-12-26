//! The on-disk form of a FAT12 or FAT16 volume, as the LV2 kernel's formatter
//! and directory writer make it. Each number is little-endian.

mod boot_sector;
mod entry;
mod name;
mod table;

pub use boot_sector::{BootSector, FAT_COUNT, RESERVED_SECTORS, ROOT_ENTRIES, SECTOR_BYTES};
pub use entry::{
    long_name_entries, long_name_entry_count, ShortEntry, ATTRIBUTE_ARCHIVE, ATTRIBUTE_DIRECTORY,
    ATTRIBUTE_SYSTEM, ENTRY_BYTES,
};
pub use name::{NameChange, ShortName, LONG_NAME_LIMIT, NUMERIC_TAIL_LIMIT};
pub use table::{FatType, CHAIN_END, FAT12_MAX_CLUSTERS, FAT16_MAX_CLUSTERS, FIRST_CLUSTER};
