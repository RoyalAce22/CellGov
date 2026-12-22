//! Run a microtest headless and convert its memory dump or TTY log into an observation.

mod config;
mod dump;
mod error;
mod invoke;
mod observe;
mod tty;

pub use config::{
    DumpRegion, ExtractionMethod, Rpcs3Config, Rpcs3Decoder, Rpcs3TestConfig, TtyRegion,
};
pub use dump::parse_dump;
pub use error::Rpcs3Error;
pub use observe::{observe, observe_from_tty};
pub use tty::{parse_tty_frame, parse_tty_log, TTY_MAGIC};
