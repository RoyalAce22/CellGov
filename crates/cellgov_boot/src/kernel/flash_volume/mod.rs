//! The volumes of the flash device, whose sectors CellGov generates:
//! - `/dev_flash`, region 2, from the files of an installed firmware;
//! - `/dev_flash2`, region 3, with no file;
//! - `/dev_flash3`, region 4, from the files of the same firmware. It is a
//!   FAT12 volume, and the others are FAT16 volumes.
//!
//! No capture holds the sectors of a console's volume. CellGov declares
//! each value of the layout. Most of the values are those of the LV2
//! kernel's own formatter and directory writer for a region of the same
//! size.
//!
//! A console capture holds the status of `/dev_flash` and of one file below
//! it. The `/dev_flash` volume agrees with both: the root directory has 512
//! entries, and each file has an attribute that gives the mode of the captured file. No
//! capture holds the status of a directory below the root, or of a file of
//! `/dev_flash3`. CellGov gives such a file the attribute of a `/dev_flash`
//! file.
//!
//! Facts: `lv2.fs.flash_file_mode`, `lv2.fs.flash_root_size`,
//! `lv2.fat.directory.stat_file_mode`, `lv2.fat.directory.stat_system_mode`,
//! `lv2.fat.directory.stat_user_mode`, `lv2.fat.directory.stat_root_size`.
//!
//! A volume is a function of the names and the bytes of the files. The
//! host's directory order, time stamps, attributes and permissions have no
//! effect.

mod error;
mod geometry;
mod place;
mod source;
mod tree;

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
