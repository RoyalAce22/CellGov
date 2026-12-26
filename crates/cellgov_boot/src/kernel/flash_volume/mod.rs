//! The `/dev_flash` volume: the sectors of region 2 of the flash device,
//! which CellGov generates from the files of an installed firmware.
//!
//! No capture holds the sectors of the console's volume. CellGov declares
//! each value of the layout. Most of the values are those of the LV2
//! kernel's own formatter and directory writer for a region of this size.
//!
//! A console capture holds the status of `/dev_flash` and of one file below
//! it. The volume agrees with both: the root directory has 512 entries, and
//! each file has the attribute of the captured file. No capture holds the
//! status of a directory below the root.
//!
//! Facts: `lv2.fs.flash_file_mode`, `lv2.fs.flash_root_size`,
//! `lv2.fat.directory.stat_file_mode`, `lv2.fat.directory.stat_system_mode`,
//! `lv2.fat.directory.stat_user_mode`, `lv2.fat.directory.stat_root_size`.
//!
//! The volume is a function of the names and the bytes of the files. The
//! host's directory order, time stamps, attributes and permissions have no
//! effect.

mod error;
mod place;
mod source;
mod tree;

pub use error::FlashVolumeError;
pub use source::FlashVolume;

/// The region of the flash device that the kernel mounts as `/dev_flash`.
///
/// CellGov's run of the 4.93 kernel reads the boot sector from this region.
pub(super) const DEV_FLASH_REGION: u64 = 2;

#[cfg(test)]
#[path = "tests/support.rs"]
mod support;

#[cfg(test)]
#[path = "tests/layout_tests.rs"]
mod layout_tests;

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
