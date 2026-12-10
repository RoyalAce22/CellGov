//! PPU ELF64 loader: copies PT_LOAD segments into guest memory and
//! resolves the entry-point OPD into `(pc, toc)`.

mod load;
mod mfc_view;
mod opd_tables;
mod phdr;
mod process_param;
mod symbols;
mod tls;

pub(crate) use cellgov_mem::be::{read_u16, read_u32, read_u64};

pub use load::*;
pub use opd_tables::*;
pub use phdr::*;
pub use process_param::*;
pub use symbols::*;
pub use tls::*;

#[cfg(test)]
#[path = "tests/shared_page_tests.rs"]
mod shared_page_tests;

#[cfg(test)]
#[path = "tests/loader_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/loader_pt_load_tests.rs"]
mod pt_load_tests;

#[cfg(test)]
#[path = "tests/loader_segment_refusal_tests.rs"]
mod segment_refusal_tests;

#[cfg(test)]
#[path = "tests/process_param_console_tests.rs"]
mod process_param_console_tests;

#[cfg(test)]
#[path = "tests/code_span_tests.rs"]
mod code_span_tests;

#[cfg(test)]
#[path = "tests/mfc_view_tests.rs"]
mod mfc_view_tests;
