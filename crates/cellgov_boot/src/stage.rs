//! The records of the stages of a boot.

use std::fmt;

use cellgov_core::AddressSpaceId;
use cellgov_diag::{event, Level, Place};

use crate::{BootSink, Stream};

/// A stage of a boot. Each one lasts until the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// The load of the title's image.
    Image,
    /// The load of the firmware modules.
    FirmwareModules,
    /// The `module_start` pass of the process with this id, or of the title.
    ModuleStart(Option<u32>),
    /// The title, whose first instruction is at this address.
    Title(u64),
    /// The load of a child process into this address space.
    ChildImage(AddressSpaceId),
    /// The child process with this id.
    Child(u32),
    /// The LV2 kernel, whose first instruction is at this address.
    Kernel(u64),
    /// The kernel's first process, whose first instruction is at this address.
    FirstProcess(u64),
}

impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Image => f.write_str("image"),
            Self::FirmwareModules => f.write_str("firmware modules"),
            Self::ModuleStart(None) => f.write_str("module_start"),
            Self::ModuleStart(Some(pid)) => write!(f, "module_start of process 0x{pid:x}"),
            Self::Title(entry) => write!(f, "title at 0x{entry:x}"),
            Self::ChildImage(space) => write!(f, "image of a child process, space {}", space.raw()),
            Self::Child(pid) => write!(f, "process 0x{pid:x}"),
            Self::Kernel(entry) => write!(f, "kernel at 0x{entry:x}"),
            Self::FirstProcess(entry) => write!(f, "first process at 0x{entry:x}"),
        }
    }
}

/// Reports that the boot is in `stage` from `at` on.
pub(crate) fn enter_stage(sink: &dyn BootSink, at: Place, stage: Stage) {
    let entered = event!("stage", "stage: {stage}", stage = stage.to_string());
    sink.report(Stream::LogOnly, Level::Info, at, entered);
}
