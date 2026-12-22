//! Compare two observations and report the first difference in each checked category.

mod driver;
mod events;
mod memory;
mod types;

pub use driver::{compare, compare_multi};
pub use types::{
    Classification, CompareMode, CompareResult, EventDivergence, MemoryDivergence,
    MultiCompareResult, StateHashDivergence,
};
