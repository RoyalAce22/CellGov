//! The facts of the GPU hypercalls, of the FIFO channel of a context, and
//! of the settings table that lv1 reads before it opens the GPU.
//!
//! Most of the facts come from the 4.93 `lv1.self`, decrypted offline and
//! read with `cellgov dev disasm`. Console captures and other sources that
//! the items name give the rest. The repository holds no byte of lv1.

mod attribute;
mod channel;
mod context;
mod context_free;
mod context_memory;
mod device_map;
mod device_unmap;
mod display_frequency;
mod display_mode;
mod flip;
mod frame_buffer_copy;
mod gpu_attribute;
mod info;
mod interrupt;
mod iomap;
mod memory;
mod memory_free;
mod mode_registers;
mod open;
mod real_address;
mod settings;

pub use self::{
    attribute::*, channel::*, context::*, context_free::*, context_memory::*, device_map::*,
    device_unmap::*, display_frequency::*, display_mode::*, flip::*, frame_buffer_copy::*,
    gpu_attribute::*, info::*, interrupt::*, iomap::*, memory::*, memory_free::*,
    mode_registers::*, open::*, real_address::*, settings::*,
};

#[cfg(test)]
#[path = "tests/attribute_tests.rs"]
mod attribute_tests;

#[cfg(test)]
#[path = "tests/context_tests.rs"]
mod context_tests;

#[cfg(test)]
#[path = "tests/iomap_tests.rs"]
mod iomap_tests;

#[cfg(test)]
#[path = "tests/iomap_console_tests.rs"]
mod iomap_console_tests;

#[cfg(test)]
#[path = "tests/memory_tests.rs"]
mod memory_tests;

#[cfg(test)]
#[path = "tests/open_tests.rs"]
mod open_tests;

#[cfg(test)]
#[path = "tests/settings_tests.rs"]
mod settings_tests;
