//! The volumes of the disk, whose sectors CellGov generates:
//! - `/dev_hdd0`, region 1, a UFS2 volume from the files of a host tree;
//! - `/dev_hdd1`, region 2, a FAT32 volume with no file ([`CacheVolume`]).
//!
//! The rest of this page describes the `/dev_hdd0` volume.
//!
//! A volume is a function of the names and the bytes of the files. The
//! host's directory order, time stamps, attributes and permissions have no
//! effect.
//!
//! No capture holds the sectors of a console's volume, so CellGov declares
//! each value of the layout:
//! - The sizes of a fragment and of a block, and the tuning values, are those
//!   of the shell's formatter.
//! - Each cylinder group is as large as its map and the last group allow.
//! - The volume is clean, as after an unmount.
//! - The volume selects soft updates, because the shell mounts no volume
//!   without them.
//! - Each file and directory has the access bits 0777, the owner 0, the
//!   group 0 and the time stamps 0.
//! - Files and directories follow each other in the order of the names. Each
//!   directory and each file with content starts a block.
//!
//! Facts: `topic:lv2.ufs.mount`, `topic:lv2.ufs.shell_check`,
//! `topic:lv2.ufs.format`.

mod cache;
mod error;
mod geometry;
mod place;
mod source;

pub use cache::CacheVolume;
pub use error::DiskVolumeError;
pub use source::DiskVolume;

#[cfg(test)]
#[path = "tests/support.rs"]
mod support;

#[cfg(test)]
#[path = "tests/layout_tests.rs"]
mod layout_tests;

#[cfg(test)]
#[path = "tests/read_back_tests.rs"]
mod read_back_tests;

#[cfg(test)]
#[path = "tests/changed_tree_tests.rs"]
mod changed_tree_tests;

#[cfg(test)]
#[path = "tests/refusal_tests.rs"]
mod refusal_tests;
