//! Generates vectors for every combination of operand classes in the model.
//!
//! Facts: `testing.float.operand_classes`, `testing.float.model_coverage`.

mod builder;
mod classes;
mod conversion;
mod double;
mod sequences;
mod single;

pub use builder::documented_vectors;
#[cfg(test)]
pub(crate) use classes::{
    double_cell, mode_name, signed_name, single_cell, DOUBLE_CLASSES, FUSED_CLASSES, SINGLE_CLASSES,
};
#[cfg(test)]
pub(crate) use conversion::{TO_FLOAT_SCALES, TO_INTEGER_SCALES};
#[cfg(test)]
pub(crate) use double::{FESD_CLASSES, FRDS_CLASSES};
#[cfg(test)]
pub(crate) use sequences::SEQUENCE_KINDS;
