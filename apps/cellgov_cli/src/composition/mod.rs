//! Reports the selected firmware and game version for boot commands. It also reports
//! selection refusals. [`cellgov_boot::compose`] resolves the selection and builds the guest tree.

pub(crate) mod banner;
pub(crate) mod refusal;

pub(crate) use cellgov_boot::compose::{compose_boot, BootComposition, ComposeInputs};
pub(crate) use cellgov_install::store::select::{FirmwareSelectError, GameVersionSelectError};
pub(crate) use refusal::ComposeError;
