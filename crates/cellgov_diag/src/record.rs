//! A record: an event with its level and its place in the run.

use cellgov_event::UnitId;

use crate::Event;

/// How serious an event is for the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Level {
    /// The event ends the run.
    Fatal,
    /// Something failed, and the run continues.
    Error,
    /// CellGov continued on a stubbed or assumed result.
    Warn,
    /// A change of boot stage, or a summary.
    Info,
    /// A detail, such as one call or one module load.
    Debug,
    /// Deep detail of one subsystem, such as each step.
    Trace,
}

/// Who runs the code that an event is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Thread {
    /// An execution unit of the runtime.
    Unit(UnitId),
    /// A PPU hardware thread that runs the real kernel.
    Hardware(u8),
}

/// Where in the run an event occurred.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Place {
    /// The step count of the runtime.
    pub step: u64,
    /// The thread, for an event of one thread.
    pub thread: Option<Thread>,
    /// The guest address of the instruction, where there is one.
    pub pc: Option<u64>,
}

impl Place {
    /// The place of an event before the first step.
    pub const START: Self = Self::at_step(0);

    /// The place of an event of no thread, after the runtime took `step` steps.
    #[must_use]
    pub const fn at_step(step: u64) -> Self {
        Self {
            step,
            thread: None,
            pc: None,
        }
    }

    /// The place of an event of `unit`, which ran the instruction at `pc`.
    #[must_use]
    pub const fn of_unit(step: u64, unit: UnitId, pc: Option<u64>) -> Self {
        Self {
            step,
            thread: Some(Thread::Unit(unit)),
            pc,
        }
    }
}

/// One event of a run, as the host reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    /// The level, which only the host side gives.
    pub level: Level,
    /// Where in the run the event occurred.
    pub at: Place,
    /// What occurred.
    pub event: Event,
}
