//! The read surface of the store, which `status` and the read verbs of
//! `firmware` and `title` share: the view, its documents, and how a
//! command prints them.
//!
//! Results go to stdout -- one JSON document under `--format json`,
//! aligned columns otherwise. Warnings and hints go to stderr.

mod collect;
mod host_text;
pub(crate) mod model;
mod render;
mod size;
mod verify;
mod view;

pub(crate) use collect::StoreView;
#[cfg(feature = "decrypt")]
pub(crate) use host_text::to_json;
pub(crate) use render::{emit, human_bytes};
pub(crate) use size::tree_bytes;
pub(crate) use verify::{finish_verify, render_entry};
pub(crate) use view::{store_root, view};

#[cfg(test)]
pub(crate) use verify::render_verify;

#[cfg(test)]
#[path = "tests/read_tests.rs"]
mod tests;
