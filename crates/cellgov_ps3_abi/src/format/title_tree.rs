//! Paths within installed and disc title trees.
//!
//! Facts: `topic:title_tree_layout`.

/// Directory that makes up the title tree in a disc image.
pub const DISC_GAME_DIR: &str = "PS3_GAME";

/// Path of the system software update relative to the disc root.
pub const DISC_UPDATE_PUP: &str = "PS3_UPDATE/PS3UPDAT.PUP";

/// The directory a title tree holds its executable under: at the root
/// of an HDD title's tree, and under [`DISC_GAME_DIR`] on a disc.
pub const USRDIR: &str = "USRDIR";

/// The disc drive's mount, as a bare directory name.
pub const BDVD_MOUNT: &str = "dev_bdvd";

/// The path the guest addresses the disc drive at.
pub const GUEST_BDVD: &str = "/dev_bdvd";

#[cfg(test)]
#[path = "tests/title_tree_tests.rs"]
mod tests;
