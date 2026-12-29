//! LV1 hypervisor ABI facts.
//!
//! Every hypercall uses these modules:
//! - [`call`]: the hypercall numbers and their register counts;
//! - [`status`]: the status codes, and the r3 values lv1 returns for
//!   them;
//! - [`table`]: the hypercall table and its live 4.93 contents;
//! - [`service_reply`]: the output registers that lv1's services write;
//! - [`dispatch`]: the answers of lv1's `sc` vector.
//!
//! Each other module holds the facts of one hypercall group:
//! - memory and page table: [`memory`], [`address_space`],
//!   [`page_table`];
//! - interrupt delivery: [`interrupt`], [`interrupt_mask`],
//!   [`event_port`], [`irq_plug`], [`io_irq_outlet`], [`pause`],
//!   [`send_event`], [`end_of_interrupt`];
//! - partition, console and time: [`partition`], [`ppe`],
//!   [`repository`], [`console`], [`console_try_flush`], [`dabr`],
//!   [`rtc`];
//! - device bus: [`device_bus`];
//! - logical SPE: [`spe`];
//! - storage: [`storage`], [`storage_read`], [`storage_device_read`],
//!   [`storage_device_write`], [`storage_status`],
//!   [`storage_registration`], [`storage_command`], [`storage_packet`],
//!   [`storage_region`],
//!   [`storage_region_acl`], [`storage_region_acl_set`],
//!   [`storage_region_delete`], [`flash_region`], [`disk_region`],
//!   [`disk_command`];
//! - GPU: [`gpu`];
//! - network device: [`network`];
//! - virtual UART: [`uart`], [`device_id`].
//!
//! A hypercall is `sc` with LEV = 1, from any privilege state. r11 holds
//! the number, and r3 onward hold the inputs. On return, r3 holds the
//! status, and r4 onward hold the outputs.

pub mod address_space;
pub mod call;
pub mod console;
pub mod console_try_flush;
pub mod dabr;
pub mod device_bus;
pub mod device_id;
pub mod disk_command;
pub mod disk_region;
pub mod dispatch;
pub mod end_of_interrupt;
pub mod event_port;
pub mod flash_region;
pub mod gpu;
pub mod interrupt;
pub mod interrupt_mask;
pub mod io_irq_outlet;
pub mod irq_plug;
pub mod memory;
pub mod network;
pub mod page_table;
pub mod partition;
pub mod pause;
pub mod ppe;
pub mod repository;
pub mod rtc;
pub mod send_event;
pub mod service_reply;
pub mod spe;
pub mod status;
pub mod storage;
pub mod storage_command;
pub mod storage_device_read;
pub mod storage_device_write;
pub mod storage_packet;
pub mod storage_read;
pub mod storage_region;
pub mod storage_region_acl;
pub mod storage_region_acl_set;
pub mod storage_region_delete;
pub mod storage_registration;
pub mod storage_status;
pub mod table;
pub mod uart;

#[cfg(test)]
#[path = "tests/boot_record_capture.rs"]
pub(crate) mod boot_record_capture;

#[cfg(test)]
#[path = "tests/r3_marks.rs"]
pub(crate) mod r3_marks;

#[cfg(test)]
#[path = "tests/capture_support.rs"]
pub(crate) mod capture_support;

#[cfg(test)]
#[path = "tests/call_rows_tests.rs"]
mod call_rows_tests;

#[cfg(test)]
#[path = "tests/handler_rows_tests.rs"]
mod handler_rows_tests;
