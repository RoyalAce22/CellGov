//! The table format that every reference archive uses: specs, parser, renderer and SQL.
//! It also holds the firmware table, which every archive refers to, and the PUP table, which only
//! the LV1 and LV2 archives refer to.
//!
//! Nothing here opens a file, and the runtime never calls this crate. It depends on no archive crate.

#![cfg_attr(test, allow(clippy::unwrap_used))]
#![cfg_attr(
    not(test),
    forbid(
        clippy::disallowed_methods,
        clippy::disallowed_macros,
        clippy::print_stdout,
        clippy::print_stderr,
        clippy::dbg_macro
    )
)]

mod firmware;
mod pup;
mod spec;
mod sql;
mod table;

pub use firmware::{
    check_firmware_rows, firmware_rows, is_version_key, FirmwareRole, FirmwareRow,
    FirmwareTableError,
};
pub use pup::{check_pup_rows, checked_pup_rows, pup_rows, PupRow, PupTableError, PupTsvError};
pub use spec::{
    Column, ColumnKind, ManifestRow, OwnerClass, TableSpec, View, FIRMWARE, FIRMWARE_GATE,
    FIRMWARE_ROLES, PUP, PUP_GATE, PUP_SHA256_FK,
};
pub use sql::{create_table_sql, import_sql, sql_banner, SQLITE_VERSION};
pub use table::{
    check_references, checked_rows, parse, render, render_sorted, ArchiveError, CheckedRow, Table,
    NONE,
};
