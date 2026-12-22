//! Installs base titles and updates and writes their [`crate::store`] records.
//! A base uses its guest-visible mount. An update uses its own store entry.

mod base;
mod error;
mod staging;
mod update;

pub use error::GameInstallError;
pub use staging::InstallOptions;

#[cfg(feature = "decrypt")]
pub use base::{install_iso, install_pkg};
pub use base::{GameInstallOutcome, ShippedFirmware, ShippedFirmwareDisposition};

#[cfg(feature = "decrypt")]
pub use update::install_update_pkg;
pub use update::UpdateInstallOutcome;

pub(crate) use staging::sha256_of;
