//! NID lookup for PS3 system libraries.
//!
//! Unresolved names use `<module>_<NID:08X>`. Module entry points have fixed NIDs.
//! The other named entries use [`crate::sha1::nid_sha1`].
//!
//! Facts: `topic:ps3_export_table`.

mod macros;
mod modules;
mod table;

pub(crate) use macros::nid_module;
pub use modules::{
    cell_gcm_sys, cell_save_data, cell_spurs, cell_sysutil, sys_fs, sys_prx_for_user, CURATED,
};
use table::NID_TABLE;

/// Returns `Some((module, function))` if the NID is known. `module` may
/// be the empty string for symbols that ship outside any named PS3
/// library (libstdc++ mangled names, libm helpers, etc.); the caller
/// can treat `("", _)` as "name resolved, module unknown".
pub fn lookup(nid: u32) -> Option<(&'static str, &'static str)> {
    NID_TABLE
        .binary_search_by_key(&nid, |entry| entry.0)
        .ok()
        .map(|i| (NID_TABLE[i].1, NID_TABLE[i].2))
}

#[cfg(test)]
#[path = "tests/nid_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/table_tests.rs"]
mod table_tests;

#[cfg(test)]
#[path = "tests/table_gen_tests.rs"]
mod table_gen_tests;

#[cfg(test)]
#[path = "tests/curated_tests.rs"]
mod curated_tests;

#[cfg(test)]
#[path = "tests/exports_tests.rs"]
mod exports_tests;
