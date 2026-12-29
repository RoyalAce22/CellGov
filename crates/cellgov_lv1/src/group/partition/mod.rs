//! The partition, logical PPE, repository, logical console and time
//! hypercalls.

pub(crate) mod console;
pub(crate) mod dabr;
pub(crate) mod partition_id;
pub(crate) mod ppe;
mod registration;
pub(crate) mod repository;
pub(crate) mod rtc;
pub(crate) mod shutdown;

pub use dabr::{DabrSetting, DabrState};
pub use registration::{PartitionChange, PartitionState};
pub(crate) use registration::{CLOCK_READ_SOURCE, DABR_SOURCE, GROUP};
pub use rtc::ClockRead;
