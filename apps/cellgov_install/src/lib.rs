//! PS3 firmware (PUP) parsing, SELF (SCE) decryption, and TAR extraction.
//!
//! Two consumers share one pipeline: the store commands peel the outer
//! SCE/PUP wrapping at install time, and the boot path calls
//! [`self_image::to_plaintext_elf`] to peel the inner SELF at load
//! time. Both live in `cellgov_cli`. That wrapper routes to
//! `sce::decrypt_self_to_elf`
//! (APP-keyed) or `npdrm::decrypt_self_to_elf_auto` (auto-detect
//! APP vs NPDRM) according to the caller's declared key policy.
//! In this crate and in the crates that link it, shipped code probes
//! for the SCE wrapper only through [`self_image`].
//! [`npdrm::read_rap`] is the one RAP reader, and its caller says
//! whether the file may be absent.
//!
//! The crate holds these parts:
//! - the PUP, SCE, SELF and TAR primitives;
//! - the operator key-vault loader, [`keys`];
//! - the firmware and game installers, which report progress through
//!   the sink trait of `cellgov_terminal`.
//!
//! The `firmware` and `title` commands of `cellgov_cli` drive the
//! installers and attach the renderer. The `keys` and `self` commands
//! drive the key-vault loader and the SELF decrypt.
//!
//! Of the shipped crates, only this crate links `aes`, `cbc`, `ctr`,
//! `hmac`, `sha1` and `flate2`. They are optional, and the `decrypt`
//! feature links them. `sha2` hashes in every build, and other crates
//! use it too.
//!
//! Firmware modules from the operator's PUP decrypt bit-identically to
//! committed per-module reference digests. A parity gate holds this
//! over the stems that the reference set covers. The operator supplies
//! the PUP, because CellGov ships no firmware. Nothing in the decrypt
//! path depends on another runner.
//!
//! Every key-consuming path -- the SCE decrypt pipeline, the NPDRM
//! klicensee derivation, PKG content decryption, and PUP HMAC
//! validation -- is behind the `decrypt` cargo feature, off by
//! default. Without it the crate parses containers and passes
//! plaintext images through, and an SCE-wrapped input is refused
//! with [`sce::SceError::DecryptFeatureDisabled`]. The key material
//! itself is the operator's: every decrypt path takes a
//! [`keys::KeyVault`] loaded from a keyfile the operator supplies, and
//! the crate ships no key value.
//!
//! APP-keyed firmware SELFs and RAP-driven NPDRM SELFs are in scope.
//! RIF-only paths (act.dat / IDPS console-identity derivation) and
//! EDAT decryption are not in scope.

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
