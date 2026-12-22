//! Installs a PUP and writes its [`crate::store`] record.
//! The completion pass adds CoreOS files to an existing entry from its source PUP.

mod complete;
mod core_os;
mod error;
mod install;
mod manifest_build;
mod prune;
mod version_txt;

pub use complete::{KernelCompletionOutcome, SelfCompletion};
pub use core_os::CoreOsOmission;
pub use error::{FirmwareInstallError, PackageFailure};
pub use install::{installed_record, FirmwareInstallOutcome, PackageSummary};
pub use manifest_build::ManifestOmission;

#[cfg(feature = "decrypt")]
pub use complete::complete_kernel;
#[cfg(feature = "decrypt")]
pub use install::install_pup;
