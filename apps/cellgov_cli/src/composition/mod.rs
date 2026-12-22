//! Renders the store selection and its refusals for boot commands.
//! [`cellgov_boot::compose`] resolves the selection and builds the guest tree.

pub(crate) mod banner;
pub(crate) mod refusal;

pub(crate) use cellgov_boot::compose::{compose_boot, BootComposition, ComposeInputs};
pub(crate) use cellgov_install::store::select::{FirmwareSelectError, GameVersionSelectError};
pub(crate) use refusal::ComposeError;
