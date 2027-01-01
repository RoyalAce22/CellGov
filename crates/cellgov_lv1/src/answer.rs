//! What a handler gives back: an answer the runtime applies, or a typed
//! refusal that stops the run.

use cellgov_diag::{Gap, Outcome, System};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, DmaWindowChange};
use cellgov_ps3_abi::lv1::call::{self as lv1_call, LOGICAL_CONSOLE_SEND_MAX, MAX_OUTPUTS};
use cellgov_ps3_abi::lv1::repository::RepositoryKey;
use cellgov_ps3_abi::lv1::service_reply::{output_source, OutputSource};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv1::table;

use crate::group::state::StateChange;
use crate::request::HypercallRequest;
use crate::return_path::{self, ExternalRaise, ReturnRegisters};

/// The values for r4 to r10, in register order.
pub type OutputRegisters = [u64; MAX_OUTPUTS as usize];

/// Bytes a logical console send gave the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsoleWrite {
    /// The console id the send named, from r3.
    pub console: u64,
    /// The byte count the send named, from r4. It can be more than
    /// [`LOGICAL_CONSOLE_SEND_MAX`].
    pub count: u64,
    /// The bytes, of which the first `len` count.
    pub data: [u8; LOGICAL_CONSOLE_SEND_MAX],
    /// How many bytes of `data` the sink takes: `count`, but at most
    /// [`LOGICAL_CONSOLE_SEND_MAX`].
    pub len: u8,
}

impl ConsoleWrite {
    /// The bytes the send carried.
    pub fn bytes(&self) -> &[u8] {
        &self.data[..usize::from(self.len)]
    }
}

/// The answer to one hypercall, which the runtime applies as effects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HypercallAnswer {
    /// The exact value for r3. Its low word holds the LV1 status code.
    /// Its high word is what lv1 puts there on that path: 0 for a
    /// zero-extended status, or the argument mark of an
    /// `allocate_memory` refusal.
    pub r3: u64,
    /// How lv1 returns to the caller.
    pub path: ReturnPath,
    /// Memory writes, at real addresses.
    pub effects: Vec<Effect>,
    /// The writes whose bytes no source gives, which the runtime marks after
    /// it lands [`Self::effects`].
    pub unsourced: Vec<UnsourcedWrite>,
    /// The part that would give a value that the handler assumed, or that
    /// would do what the handler left out, or `None`.
    ///
    /// A value that CellGov declares for its own console, such as the MAC
    /// address or the clock origin, is not assumed: it differs per console.
    pub assumed: Option<Gap>,
    /// The bytes of a logical console send, or `None`.
    pub console: Option<ConsoleWrite>,
    /// The page table and large page sizes that the calling thread
    /// loads, which the runtime gives the thread.
    pub page_table: Option<PageTableLoad>,
    /// The changes to the partition's device DMA windows, which the
    /// runtime applies to the caller's memory in order.
    pub dma_windows: Vec<DmaWindowChange>,
    /// The changes to the hypercall groups' state, which the hypervisor
    /// applies in order.
    pub changes: Vec<StateChange>,
    /// Whether lv1 pauses the calling thread at the call.
    ///
    /// When it is set, the runtime parks the caller. The caller gets the
    /// return only when a wake makes it runnable again.
    pub pauses_caller: bool,
    /// The external interrupt that lv1's return raises for the caller,
    /// or `None` when it raises none. The hypervisor sets it as it
    /// dispatches the call.
    pub external: Option<ExternalRaise>,
    /// Whether the return to the caller writes DEC = 0, as it does when lv1
    /// takes the caller's decrementer interrupt in the handler. The
    /// hypervisor sets it as it dispatches the call.
    pub clears_decrementer: bool,
    /// Each paused thread that the call woke, which returns from its
    /// `pause`. The hypervisor sets it as it dispatches the call.
    pub resumed: Vec<ThreadResume>,
    /// Each running thread that the call sent an interprocessor
    /// interrupt. The hypervisor sets it as it dispatches the call.
    pub interrupted: Vec<ThreadInterrupt>,
}

/// A memory write of lv1 whose bytes no source gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsourcedWrite {
    /// The real addresses that lv1 writes.
    pub range: ByteRange,
    /// What lv1 writes there, for the text of a stop.
    pub what: &'static str,
}

/// A running thread that a call sent an interprocessor interrupt, and
/// the external interrupt that lv1's handler then raises for it.
///
/// The thread takes the interprocessor interrupt at its next instruction
/// boundary; see [`cellgov_ps3_abi::lv1::interrupt_mask`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadInterrupt {
    /// The PPE hardware thread.
    pub thread: u8,
    /// The external interrupt that the handler raises, or `None` when its
    /// shadow test finds no bit.
    pub external: Option<ExternalRaise>,
    /// Whether the handler writes DEC = 0, as it does for a negative
    /// decrementer.
    pub clears_decrementer: bool,
}

/// A paused thread that a wake ended, and what its return from `pause`
/// does to the thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadResume {
    /// The PPE hardware thread.
    pub thread: u8,
    /// The external interrupt of its return, or `None`.
    pub external: Option<ExternalRaise>,
    /// Whether the return writes DEC = 0. When the byte at +1830 of the
    /// thread's context is set, lv1's `hrfid` return clears the byte and
    /// writes DEC = 0.
    ///
    /// Facts: `lv1.dispatch.hrfid_return.decrementer_byte`.
    pub clears_decrementer: bool,
}

/// How lv1's vector returns to the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnPath {
    /// The `hrfid` that every number in the table takes, which loads r4
    /// to r10 with these values [OFW-4.93 lv1 a:0x1040-0x1068].
    Table(OutputRegisters),
    /// The `rfid` for a number past the end of the table, which leaves r4
    /// to r10 as the caller had them [OFW-4.93 lv1 a:0x0C44-0x0C58].
    PastTheTable(ReturnRegisters),
}

/// The translation registers that lv1 loads on the calling thread when
/// it selects an address space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageTableLoad {
    /// SDR1: the page table's real address and size.
    pub sdr1: u64,
    /// HID6\[LB\] as a 4-bit value, LB bit 0 most significant.
    pub lb: u8,
}

impl HypercallAnswer {
    /// `LV1_SUCCESS` with `outputs` from r4, as [`Self::lv1_status`]
    /// returns them.
    pub fn success<const N: usize>(outputs: [u64; N]) -> Self {
        Self::lv1_status(zero_extended(LV1_SUCCESS), outputs)
    }

    /// Builds an lv1 table answer with no memory write.
    ///
    /// The answer places `outputs` at r4 and clears the remaining registers through r10.
    /// Use this for handlers with known outputs. After a call that lv1 sends to a
    /// service, some cleared registers are unsourced; see [`Self::output_source`].
    ///
    /// Facts: `topic:lv1.dispatch.sc_vector`, `topic:lv1.dispatch.hrfid_return`.
    pub fn lv1_status<const N: usize>(r3: u64, outputs: [u64; N]) -> Self {
        const { assert!(N <= MAX_OUTPUTS as usize, "more outputs than r4 to r10") };
        let mut registers = OutputRegisters::default();
        registers[..N].copy_from_slice(&outputs);
        Self::with_path(r3, ReturnPath::Table(registers))
    }

    /// The exact `r3` of the past-the-table return and the `registers` it
    /// leaves, with r4 to r10 as the caller had them and no memory write.
    pub(crate) fn past_the_table(r3: u64, registers: ReturnRegisters) -> Self {
        Self::with_path(r3, ReturnPath::PastTheTable(registers))
    }

    /// The values for r4 to r10 that lv1's return loads, or `None` where
    /// lv1's return leaves r4 to r10 as the caller had them.
    pub fn outputs(&self) -> Option<OutputRegisters> {
        match self.path {
            ReturnPath::Table(outputs) => Some(outputs),
            ReturnPath::PastTheTable(_) => None,
        }
    }

    /// Which of the values for r4 to r10 have a source, in the answer to
    /// `request` from a hypervisor for the firmware version `firmware`.
    ///
    /// In a register with no source, lv1 leaves data from its stack, and
    /// CellGov gives 0. After a past-the-table return, each register keeps the
    /// caller's value, so the answer is [`OutputSource::Every`].
    ///
    /// The r5 of a repository read counts as a register with a source also when
    /// no source observes the node's second value. CellGov then gives 0 in r5.
    ///
    /// Facts: `topic:lv1.dispatch.service_reply`, `hcall:allocate_io_segment`.
    pub fn output_source(
        &self,
        request: &HypercallRequest,
        firmware: Option<&str>,
    ) -> OutputSource {
        match (self.path, firmware) {
            (ReturnPath::PastTheTable(_), _) => OutputSource::Every,
            (ReturnPath::Table(_), Some(fw)) => {
                output_source(fw, request.number, request.problem_state, self.r3)
            }
            (ReturnPath::Table(_), None) => OutputSource::Unknown,
        }
    }

    /// The answer, in which the handler assumed the value of `gap` or left out
    /// the part that `gap` names.
    pub(crate) fn assuming(mut self, gap: Gap) -> Self {
        self.assumed = Some(gap);
        self
    }

    /// The part that the answer to `request` lacks, or `None` when each value
    /// has a source and the handler left out no part.
    ///
    /// The part is one of these:
    ///
    /// - [`Self::assumed`];
    /// - a memory write of [`Self::unsourced`];
    /// - a register that [`Self::output_source`] leaves out.
    ///
    /// The result covers no change that a handler makes to CTR, CR or the
    /// reservation; see [`return_path::table`].
    fn assumed_part(&self, request: &HypercallRequest, firmware: Option<&str>) -> Option<Gap> {
        if self.assumed.is_some() {
            return self.assumed;
        }
        if let Some(write) = self.unsourced.first() {
            return Some(unmodelled(write.what));
        }
        match self.output_source(request, firmware) {
            OutputSource::Every => None,
            OutputSource::Service(count) if count >= MAX_OUTPUTS => None,
            OutputSource::Service(_) => Some(unmodelled(
                "the registers that a service of lv1 leaves unset",
            )),
            OutputSource::Unknown => Some(
                unmodelled("the registers that lv1 leaves unset")
                    .needs("a capture of lv1's hypercall table at this firmware"),
            ),
        }
    }

    /// What lv1's return leaves in r0, r11, r12, CR, LR and CTR for
    /// `request`, from a hypervisor for the firmware version `firmware`.
    ///
    /// A return that enters the vector leaves the vector in r11 and the new
    /// MSR in r12; see [`ExternalRaise::Deliver`]. A return that sets
    /// LPCR\[MER\] changes no saved register [OFW-4.93 lv1 a:0x191C-0x1928].
    pub fn return_registers(
        &self,
        request: &HypercallRequest,
        firmware: Option<&str>,
    ) -> ReturnRegisters {
        let delivery = self.external.and_then(ExternalRaise::delivery);
        let ctr =
            || firmware.and_then(|fw| table::return_ctr(fw, request.number, request.problem_state));
        let mut registers = match (self.path, delivery) {
            (ReturnPath::Table(_), None) => {
                return_path::table(request.problem_state, firmware, ctr())
            }
            (ReturnPath::Table(_), Some(delivery)) => {
                return_path::delivering_table(request.problem_state, firmware, ctr(), delivery)
            }
            (ReturnPath::PastTheTable(registers), _) => return registers,
        };
        if let Some(cr0) = return_path::decrementer_cr0(self.clears_decrementer) {
            registers.cr[0] = Some(cr0);
        }
        registers
    }

    fn with_path(r3: u64, path: ReturnPath) -> Self {
        Self {
            r3,
            path,
            effects: Vec::new(),
            unsourced: Vec::new(),
            assumed: None,
            console: None,
            page_table: None,
            dma_windows: Vec::new(),
            changes: Vec::new(),
            pauses_caller: false,
            external: None,
            clears_decrementer: false,
            resumed: Vec::new(),
            interrupted: Vec::new(),
        }
    }

    /// Adds `change` to the changes the hypervisor applies.
    pub fn push_change(&mut self, change: impl Into<StateChange>) {
        self.changes.push(change.into());
    }
}

/// Why CellGov's hypervisor stops the run at a hypercall, or at a
/// thread's take of a mediated external interrupt.
///
/// A hypercall refusal answers nothing: the caller sees no r3 and does
/// not step past `sc`. A take refusal stops the run after the thread
/// entered the vector. A partition shutdown is a call that lv1 accepts,
/// and CellGov stops the run at it as at a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HypercallRefusal {
    /// No handler answers the number: the null backend.
    Unmodelled {
        /// The hypercall number.
        number: u64,
        /// The unit that made the call.
        unit: UnitId,
        /// The address of its `sc`.
        pc: u64,
    },
    /// A problem-state call at a firmware whose live hypercall table no
    /// console capture gives, so whether its entry is problem-state
    /// callable is not known.
    ProblemState {
        /// The hypercall number.
        number: u64,
        /// The unit that made the call.
        unit: UnitId,
        /// The address of its `sc`.
        pc: u64,
    },
    /// A handler exists, and the model does not cover these inputs.
    UnmodelledInput {
        /// The hypercall number.
        number: u64,
        /// The unit that made the call.
        unit: UnitId,
        /// The address of its `sc`.
        pc: u64,
        /// The inputs the model does not cover.
        what: Gap,
    },
    /// A handler must read a byte that a device owns, so CellGov does not
    /// know the byte's value. The storage of the byte exists.
    DeviceOwnedByte {
        /// The hypercall number.
        number: u64,
        /// The unit that made the call.
        unit: UnitId,
        /// The address of its `sc`.
        pc: u64,
        /// The access that reaches the byte.
        what: &'static str,
        /// The real address of the first owned byte of the access.
        addr: u64,
        /// The real address of the first word of the lowest register file
        /// that owns the byte.
        owner: u64,
        /// The number of register files that own the byte. The number is
        /// more than 1 when the owned ranges of two files overlap.
        owners: u32,
    },
    /// A repository read named a node that no source gives values for.
    RepositoryNode {
        /// The partition and the raw key words of the read.
        key: RepositoryKey,
        /// The unit that made the call.
        unit: UnitId,
        /// The address of its `sc`.
        pc: u64,
    },
    /// A repository read named a node whose source does not observe the
    /// second value, from a site that no analysis shows discards it.
    RepositorySecondValueUnobserved {
        /// The partition and the raw key words of the read.
        key: RepositoryKey,
        /// The unit that made the call.
        unit: UnitId,
        /// The address of its `sc`.
        pc: u64,
        /// The link register at the `sc`.
        lr: u64,
    },
    /// A `write_virtual_uart` call completes a request on the system
    /// manager's port, and CellGov does not hold every input of the reply.
    SystemManagerRequest {
        /// The unit that made the call.
        unit: UnitId,
        /// The address of its `sc`.
        pc: u64,
        /// The service id that the request header gives.
        service: u16,
    },
    /// A `write_virtual_uart` call completes a request on the dispatcher
    /// manager's port, and no source gives a part of the reply.
    DispatcherRequest {
        /// The unit that made the call.
        unit: UnitId,
        /// The address of its `sc`.
        pc: u64,
        /// The service id that the request header gives.
        service: u32,
        /// The request id that the request bytes start with. The value is
        /// `None` when the header counts fewer than 8 request bytes.
        request: Option<u64>,
        /// The authority id of the request, when `part` depends on it.
        authority: Option<u64>,
        /// The EEPROM offset of the request, when `part` depends on it.
        eeprom_offset: Option<u32>,
        /// The part of the reply that no source gives.
        part: &'static str,
    },
    /// A `storage_send_device_command` call is a case that the model does
    /// not cover.
    ///
    /// The completion of a flush that such a call requests can also give
    /// this refusal.
    StorageCommand {
        /// The unit that made the call.
        unit: UnitId,
        /// The address of its `sc`.
        pc: u64,
        /// The device id that the call gives in r3.
        device: u64,
        /// The command id, the low word of the call's r4.
        command: u32,
        /// The case that the model does not cover.
        what: Gap,
    },
    /// lv1 accepted a request to end the caller's partition.
    ///
    /// lv1 returns `LV1_SUCCESS` to the caller, and the partition ends
    /// after the return, at a time that CellGov does not model. So
    /// CellGov ends the run at the call.
    PartitionShutdown {
        /// The unit that made the call.
        unit: UnitId,
        /// The address of its `sc`.
        pc: u64,
        /// The command that the call gives in r3.
        command: u64,
    },
    /// A thread took a mediated external interrupt in a case that the
    /// model of lv1's handler does not cover.
    MediatedExternal {
        /// The unit that took the interrupt.
        unit: UnitId,
        /// The address that the interrupt saved in SRR0.
        pc: u64,
        /// The case that the model does not cover.
        what: Gap,
    },
    /// lv1's event for a device interrupt is a case that the model does
    /// not cover.
    DeviceInterrupt {
        /// The device interrupt id.
        interrupt: u64,
        /// The case that the model does not cover.
        what: Gap,
    },
    /// lv1's event for a display head is a case that the model does not
    /// cover.
    DisplayEvent {
        /// The irq outlet at which the model stops, or 0 when it stops
        /// before it signals an outlet.
        outlet: u64,
        /// The case that the model does not cover.
        what: Gap,
    },
    /// lv1's answer to an interrupt of a physical SPU is a case that the
    /// model does not cover.
    SpuInterrupt {
        /// The physical SPU, by the index that `enable_logical_spe` takes.
        spu: u64,
        /// The interrupt class.
        class: u64,
        /// The case that the model does not cover.
        what: Gap,
    },
}

impl std::error::Error for HypercallRefusal {}

/// Where the run stopped, and the values of the case: its ids and addresses.
impl std::fmt::Display for HypercallRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.place(), self.case())
    }
}

impl HypercallRefusal {
    /// The call or the interrupt at which the run stopped.
    pub fn place(&self) -> String {
        let call = |number: u64, unit: &UnitId, pc: &u64| {
            format!("hypercall {number} from {unit:?} at pc 0x{pc:016x}")
        };
        match self {
            Self::Unmodelled { number, unit, pc }
            | Self::UnmodelledInput {
                number, unit, pc, ..
            }
            | Self::DeviceOwnedByte {
                number, unit, pc, ..
            } => call(*number, unit, pc),
            Self::ProblemState { number, unit, pc } => {
                format!("problem-state {}", call(*number, unit, pc))
            }
            Self::RepositoryNode { unit, pc, .. } => {
                format!("repository read from {unit:?} at pc 0x{pc:016x}")
            }
            Self::RepositorySecondValueUnobserved { unit, pc, lr, .. } => {
                format!("repository read from {unit:?} at pc 0x{pc:016x}, lr 0x{lr:016x}")
            }
            Self::SystemManagerRequest { unit, pc, .. }
            | Self::DispatcherRequest { unit, pc, .. } => {
                call(lv1_call::WRITE_VIRTUAL_UART, unit, pc)
            }
            Self::StorageCommand { unit, pc, .. } => {
                call(lv1_call::STORAGE_SEND_DEVICE_COMMAND, unit, pc)
            }
            Self::PartitionShutdown { unit, pc, .. } => {
                call(lv1_call::SHUTDOWN_LOGICAL_PARTITION, unit, pc)
            }
            Self::MediatedExternal { unit, pc, .. } => {
                format!("the mediated external interrupt that {unit:?} took at pc 0x{pc:016x}")
            }
            Self::DeviceInterrupt { interrupt, .. } => {
                format!("the device interrupt {interrupt}")
            }
            Self::DisplayEvent { outlet, .. } => {
                format!("the display event with the irq outlet {outlet}")
            }
            Self::SpuInterrupt { spu, class, .. } => {
                format!("the class {class} interrupt of physical SPU {spu}")
            }
        }
    }

    /// The part of lv1 that CellGov does not model, or `None` for a partition
    /// shutdown, which the guest asks for.
    pub fn gap(&self) -> Option<Gap> {
        let lv1 = |thing| Gap::not_modelled(System::Lv1, thing);
        Some(match self {
            Self::Unmodelled { number, .. } => {
                lv1(lv1_call::lookup(*number).map_or("a hypercall with no name", |row| row.name))
            }
            Self::ProblemState { .. } => lv1("a hypercall from problem state")
                .needs("a capture of lv1's hypercall table at this firmware"),
            Self::UnmodelledInput { what, .. }
            | Self::MediatedExternal { what, .. }
            | Self::DeviceInterrupt { what, .. }
            | Self::DisplayEvent { what, .. }
            | Self::SpuInterrupt { what, .. }
            | Self::StorageCommand { what, .. } => *what,
            Self::DeviceOwnedByte { .. } => lv1("the value of a byte that a device owns"),
            Self::RepositoryNode { .. } => lv1("the values of a repository node"),
            Self::RepositorySecondValueUnobserved { .. } => SECOND_VALUE,
            Self::SystemManagerRequest { .. } => lv1("the system manager's reply to a request"),
            Self::DispatcherRequest { part, .. } => {
                lv1("the dispatcher manager's reply to a request").needs(part)
            }
            Self::PartitionShutdown { .. } => return None,
        })
    }

    /// The ids and the addresses of the case.
    pub fn case(&self) -> String {
        let node = |key: &RepositoryKey| format!("repository node {key}");
        match self {
            Self::Unmodelled { number, .. } | Self::ProblemState { number, .. } => {
                let name = lv1_call::lookup(*number).map_or("", |row| row.name);
                let space = if name.is_empty() { "" } else { " " };
                format!("hypercall {number}{space}{name}")
            }
            Self::UnmodelledInput { what, .. }
            | Self::MediatedExternal { what, .. }
            | Self::DeviceInterrupt { what, .. }
            | Self::DisplayEvent { what, .. }
            | Self::SpuInterrupt { what, .. } => what.thing.to_owned(),
            Self::DeviceOwnedByte {
                what,
                addr,
                owner,
                owners,
                ..
            } => format!(
                "{what} at real 0x{addr:016x}, a byte that the device of the register file at real \
                 0x{owner:016x} owns (owners: {owners})"
            ),
            Self::RepositoryNode { key, .. } => node(key),
            Self::RepositorySecondValueUnobserved { key, .. } => {
                format!("the second value of {}", node(key))
            }
            Self::SystemManagerRequest { service, .. } => {
                format!("the system manager's reply to a request of service id 0x{service:04x}")
            }
            Self::DispatcherRequest {
                service,
                request,
                authority,
                eeprom_offset,
                part,
                ..
            } => {
                let request = RequestId {
                    request: *request,
                    authority: *authority,
                    eeprom_offset: *eeprom_offset,
                };
                format!(
                    "the reply to {request} of service 0x{service:x} on the dispatcher manager's \
                     port ({part})"
                )
            }
            Self::StorageCommand {
                device,
                command,
                what,
                ..
            } => format!(
                "{}, with command 0x{command:x} to storage device 0x{device:x}",
                what.thing
            ),
            Self::PartitionShutdown { command, .. } => {
                format!("the partition ends, with command 0x{command:x}")
            }
        }
    }

    /// The hypercall number the refusal names, or `None` for the take of
    /// a mediated external interrupt, a device interrupt, a display event or
    /// an interrupt of an SPU.
    pub fn number(&self) -> Option<u64> {
        match self {
            Self::Unmodelled { number, .. }
            | Self::ProblemState { number, .. }
            | Self::UnmodelledInput { number, .. }
            | Self::DeviceOwnedByte { number, .. } => Some(*number),
            Self::RepositoryNode { .. } | Self::RepositorySecondValueUnobserved { .. } => {
                Some(cellgov_ps3_abi::lv1::call::READ_REPOSITORY_NODE)
            }
            Self::SystemManagerRequest { .. } | Self::DispatcherRequest { .. } => {
                Some(cellgov_ps3_abi::lv1::call::WRITE_VIRTUAL_UART)
            }
            Self::StorageCommand { .. } => {
                Some(cellgov_ps3_abi::lv1::call::STORAGE_SEND_DEVICE_COMMAND)
            }
            Self::PartitionShutdown { .. } => {
                Some(cellgov_ps3_abi::lv1::call::SHUTDOWN_LOGICAL_PARTITION)
            }
            Self::MediatedExternal { .. } | Self::DeviceInterrupt { .. } => None,
            // No hypercall gives a display event.
            Self::DisplayEvent { .. } => None,
            Self::SpuInterrupt { .. } => None,
        }
    }
}

/// The request that a [`HypercallRefusal::DispatcherRequest`] names.
struct RequestId {
    request: Option<u64>,
    authority: Option<u64>,
    eeprom_offset: Option<u32>,
}

impl std::fmt::Display for RequestId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.request {
            Some(id) => write!(f, "request 0x{id:x}")?,
            None => f.write_str("a request with no request id")?,
        }
        if let Some(id) = self.authority {
            write!(f, " with the authority id 0x{id:016x}")?;
        }
        if let Some(offset) = self.eeprom_offset {
            write!(f, " for the EEPROM offset 0x{offset:05x}")?;
        }
        Ok(())
    }
}

/// A case that CellGov does not model, which a call, a take, a device
/// interrupt, a display event or an interrupt of an SPU finds.
///
/// Each of these refusals names `what`:
///
/// - for a call, [`HypercallRefusal::UnmodelledInput`], or
///   [`HypercallRefusal::StorageCommand`] for `storage_send_device_command`;
/// - for a take, [`HypercallRefusal::MediatedExternal`];
/// - for a device interrupt's event, [`HypercallRefusal::DeviceInterrupt`];
/// - for a display event, [`HypercallRefusal::DisplayEvent`];
/// - for an interrupt of an SPU, [`HypercallRefusal::SpuInterrupt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{}", what.thing)]
pub(crate) struct UnmodelledError {
    /// The case, as the refusal names it.
    pub(crate) what: Gap,
}

/// The gap of a repository node whose source does not observe r5.
pub(crate) const SECOND_VALUE: Gap = unmodelled("the second value of a repository node");

/// The gap of the case `what` of lv1.
pub(crate) const fn unmodelled(what: &'static str) -> Gap {
    Gap::not_modelled(System::Lv1, what)
}

impl UnmodelledError {
    /// The error for the case `what`.
    pub(crate) const fn new(what: &'static str) -> Self {
        Self {
            what: unmodelled(what),
        }
    }

    /// The error, limited to the case `when`.
    pub(crate) const fn when(self, when: &'static str) -> Self {
        Self {
            what: self.what.when(when),
        }
    }

    /// The error, which depends on `needs`.
    pub(crate) const fn needs(self, needs: &'static str) -> Self {
        Self {
            what: self.what.needs(needs),
        }
    }

    /// The refusal of `request` for this case.
    pub(crate) fn refusal(self, request: &HypercallRequest) -> HypercallDisposition {
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
            number: request.number,
            unit: request.unit,
            pc: request.pc,
            what: self.what,
        })
    }
}

/// What a handler gives back.
#[allow(
    clippy::large_enum_variant,
    reason = "a disposition lives for one dispatch, and a boxed answer costs an allocation per call"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HypercallDisposition {
    /// The runtime applies the answer.
    Answered(HypercallAnswer),
    /// The run stops at the call.
    Refused(HypercallRefusal),
}

impl HypercallDisposition {
    /// What CellGov did with `request`, which it answered or refused with this
    /// disposition, from a hypervisor for the firmware version `firmware`.
    ///
    /// The guest asks for a partition shutdown, so that stop is a handled call.
    /// A value that a handler assumed, or a part that it left out, counts only
    /// when the handler names it in [`HypercallAnswer::assumed`] or
    /// [`HypercallAnswer::unsourced`].
    pub fn outcome(&self, request: &HypercallRequest, firmware: Option<&str>) -> Outcome {
        match self {
            Self::Answered(answer) => answer
                .assumed_part(request, firmware)
                .map_or(Outcome::Handled, Outcome::Stubbed),
            Self::Refused(refusal) => refusal.gap().map_or(Outcome::Handled, Outcome::Missing),
        }
    }
}

#[cfg(test)]
#[path = "tests/answer_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/answer_output_source_tests.rs"]
mod output_source_tests;

#[cfg(test)]
#[path = "tests/outcome_tests.rs"]
mod outcome_tests;
