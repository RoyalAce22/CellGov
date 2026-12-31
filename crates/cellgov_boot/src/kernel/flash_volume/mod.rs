//! The volumes of the flash device, whose sectors CellGov generates:
//! - `/dev_flash`, region 2, from the files of an installed firmware;
//! - `/dev_flash2`, region 3, with no file;
//! - `/dev_flash3`, region 4, from the files of the same firmware. It is a
//!   FAT12 volume, and the others are FAT16 volumes.
//!
//! A volume is a function of the names and the bytes of the files. The
//! host's directory order, time stamps, attributes and permissions have no
//! effect.
//!
//! No capture holds the sectors of a console's volume, so CellGov declares
//! each value of the layout. Most values are those of the LV2 kernel's
//! formatter and directory writer for a region of the same size.
//!
//! The 512 root entries agree with the console status of `/dev_flash`. The
//! attributes agree with the console status of these paths:
//! - one file and five directories below `/dev_flash`;
//! - two files and two directories below `/dev_flash3`.
//!
//! CellGov gives each other file and directory of a volume the attribute of the
//! captured ones. A status does not show the bit 0x20 of a file. CellGov sets
//! it, as the directory writer does.
//!
//! The clusters of `/dev_flash` do not agree. The sizes that the console gives
//! for its directories need clusters of 8,192 bytes, and the generated volume
//! has clusters of 4,096 bytes.
//!
//! Facts: `lv2.fs.flash_file_mode`, `lv2.fs.flash_directory_mode`,
//! `lv2.fs.flash3_file_mode`, `lv2.fs.flash_root_size`,
//! `lv2.fs.flash_directory_sizes`, `lv2.fat.directory.stat_directory_size`,
//! `lv2.fat.directory.stat_file_mode`, `lv2.fat.directory.stat_directory_mode`,
//! `lv2.fat.directory.stat_system_mode`, `lv2.fat.directory.stat_hidden_mode`,
//! `lv2.fat.directory.stat_owner`, `lv2.fat.directory.stat_root_size`,
//! `lv2.fat.entry_write.file_attribute`.

mod error;
mod geometry;
mod place;
mod source;

pub use error::FlashVolumeError;
pub use source::FlashVolume;

#[cfg(test)]
#[path = "tests/support.rs"]
mod support;

#[cfg(test)]
#[path = "tests/layout_tests.rs"]
mod layout_tests;

#[cfg(test)]
#[path = "tests/empty_volume_tests.rs"]
mod empty_volume_tests;

#[cfg(test)]
#[path = "tests/dev_flash3_tests.rs"]
mod dev_flash3_tests;

#[cfg(test)]
#[path = "tests/console_status_tests.rs"]
mod console_status_tests;

#[cfg(test)]
#[path = "tests/read_back_tests.rs"]
mod read_back_tests;

#[cfg(test)]
#[path = "tests/changed_tree_tests.rs"]
mod changed_tree_tests;

#[cfg(test)]
#[path = "tests/refusal_tests.rs"]
mod refusal_tests;
