//! The PS3 process boot. A title ELF and an installed firmware tree go
//! in; a runtime one `step()` from the title's first instruction comes
//! out. The step drivers carry that runtime to a terminal state.
//!
//! The crate owns image placement, firmware PRX loading and import
//! resolution, TLS and kernel-context setup, the `module_start` pass,
//! and the diagnostic and throughput step loops with their fault
//! classifiers. [`manifest`] holds the title registry that the CLI's
//! boot, store and doc commands read. [`compose`]
//! resolves the store's firmware and title selections into the guest
//! tree a boot runs against. [`kernel`] maps the selected firmware's
//! LV2 kernel at its link address. The crate writes to no console and
//! ends no process: every refusal is a typed error, [`BootError`] for
//! the boot itself, and every record of narration goes to a
//! caller-supplied [`BootSink`].

#![cfg_attr(test, allow(clippy::unwrap_used))]

mod call_log;
mod child_init;
mod content;
mod env;
mod error;
mod guest_args;
mod host_path;
mod keys;
mod mounts;
mod prescan_format;
mod sink;
mod stack_walk;
mod stage;
mod stop_text;

pub mod classifier_context;
pub mod compose;
pub mod diag;
pub mod kernel;
pub mod manifest;
pub mod observation;
pub mod prepare;
pub mod prx;
pub mod step_loop;
pub mod taps;

pub use call_log::{first_invariant_break, invariant_break_summary, report_gaps};
pub use child_init::{ChildInitError, ChildInitPlans};
pub use content::{ContentBaseSource, ContentRegisterError};
pub use env::EnvBoolError;
pub use error::{BootError, NarrowError};
pub use guest_args::GuestArgsError;
pub use keys::KeyVaultSource;
pub use mounts::{ComposedMount, MountRegisterError};
pub use sink::{now, BootSink, GuestProcess, GuestStream, NullSink, Stream};
pub use stop_text::{refusal_place_text, refusal_text, spu_mfc_text, unsourced_text};
pub use taps::{DebugTaps, NoTaps};
