//! Installs PS3 firmware and games from operator-supplied files.
//! The CLI calls the installers and attaches a progress renderer.
//!
//! Use [`self_image`] to open executable images and [`keys`] to load the
//! operator's key vault. Key-consuming operations require the optional
//! `decrypt` feature. Other builds parse containers and load plaintext images.
//!
//! Outside tests, only this crate links `aes`, `cbc`, `ctr`, `hmac`, `sha1` and `flate2`.
//! The crate opens NPDRM content with a RAP file, or with the free klicensee when the
//! license is free. It does not handle content that only a RIF and `act.dat` can open,
//! and it does not decrypt EDAT files.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the firmware section trace and the scratch-dir drop refusal write to the operator's terminal"
)]
#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod container;
pub mod core_os;
mod field;
pub mod firmware_install;
pub mod firmware_uninstall;
pub mod firmware_verify;
mod fs_util;
pub mod game_install;
pub mod game_uninstall;
pub mod iso;
#[cfg(feature = "decrypt")]
pub mod kernel_decrypt;
pub mod keys;
pub mod manifest;
pub mod npdrm;
pub mod param_sfo;
pub mod pkg;
pub mod progress;
pub mod pup;
pub mod pup_verify;
pub mod sce;
pub mod self_image;
pub mod store;
pub mod system_ver;
pub mod tar;

#[cfg(test)]
pub(crate) mod scratch_dir;

#[cfg(test)]
pub(crate) mod test_support;

#[cfg(test)]
#[path = "tests/lib_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/store_lock_tests.rs"]
mod store_lock_tests;
