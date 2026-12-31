//! The on-disk form of a FAT12 or FAT16 volume, and of a FAT32 volume with no
//! file, as the LV2 kernel's formatter and directory writer make them. Each
//! number is little-endian.

mod boot_sector;
mod entry;
mod fat32;
mod name;
mod table;

pub use boot_sector::{BootSector, FAT_COUNT, RESERVED_SECTORS, ROOT_ENTRIES, SECTOR_BYTES};
pub use entry::{
    long_name_entries, long_name_entry_count, ShortEntry, ATTRIBUTE_ARCHIVE, ATTRIBUTE_DIRECTORY,
    ATTRIBUTE_HIDDEN, ATTRIBUTE_SYSTEM, ENTRY_BYTES,
};
pub use fat32::{
    fat32_info_sector, Fat32BootSector, FAT32_BOOT_COPY_SECTOR, FAT32_CLUSTER_SECTORS,
    FAT32_ENTRY_BYTES, FAT32_FIRST_BYTES, FAT32_INFO_SECTOR, FAT32_RESERVED_SECTORS,
};
pub use name::{NameChange, ShortName, LONG_NAME_LIMIT, NUMERIC_TAIL_LIMIT};
pub use table::{FatType, CHAIN_END, FAT12_MAX_CLUSTERS, FAT16_MAX_CLUSTERS, FIRST_CLUSTER};
