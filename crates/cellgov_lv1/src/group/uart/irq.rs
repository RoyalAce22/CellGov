//! Hypercall 166, `configure_virtual_uart_irq`: the call gives the
//! partition's virtual UART an irq outlet and a 32-byte interrupt bitmap.
//!
//! lv1 constructs the outlet with a copy of the event receive port
//! constructor. `connect_irq_plug_ext` connects it as it connects an irq
//! outlet of a logical SPE. So the answer gives the outlet to the
//! interrupt group's irq outlets. The virtual UART group keeps the outlet
//! id and the bitmap address, and hashes them.
//!
//! A console capture gives the outlet id of the GameOS kernel's call by
//! the call's `sc` address. So the handler reads
//! [`HypercallRequest::pc`], although lv1 does not.
//!
//! Facts: `topic:lv1.uart.configure_step`, `topic:lv1.uart.irq_outlet`.

use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::call::CONFIGURE_VIRTUAL_UART_IRQ;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv1::uart::{
    game_os_virtual_uart_outlet, virtual_uart_irq_bitmap_in_small_page, virtual_uart_irq_handler,
    CONFIGURE_VIRTUAL_UART_IRQ_CONFIGURED_R3, CONFIGURE_VIRTUAL_UART_IRQ_NO_REGION_R3,
    CONFIGURE_VIRTUAL_UART_IRQ_PAGE_R3, CONFIGURE_VIRTUAL_UART_IRQ_REGION_R3,
    VIRTUAL_UART_IRQ_ADDRESS_MAX, VIRTUAL_UART_IRQ_BITMAP_BYTES,
};

use super::buffer::{self, BufferCheck, BufferRegion};
use super::shadow::UART_SHADOW_DOUBLEWORDS;
use super::{UartChange, UartState};
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::object_table::{CapturedIdRefusal, ObjectTable};
use crate::group::interrupt::InterruptChange;
use crate::group::memory::region::{self as memory, MemoryRegion, MemoryState};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: CONFIGURE_VIRTUAL_UART_IRQ,
    name: "configure_virtual_uart_irq",
    cost: None,
    handler: |request, input| {
        configure_irq(
            request,
            input.firmware,
            &IrqState {
                uart: input.groups.uart(),
                objects: ObjectTable {
                    ports: input.groups.interrupt().ports(),
                    spes: input.groups.spe().spes(),
                    spaces: input.groups.memory().spaces(),
                },
                memory: input.groups.memory().regions(),
                storage: input.storage,
            },
        )
    },
}];

/// The interrupt configuration that `configure_virtual_uart_irq` gave the
/// partition's virtual UART.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualUartIrq {
    /// The id of the virtual UART's irq outlet, from r4 of the answer.
    pub outlet: u64,
    /// The bitmap's real address, which lv1 keeps after it translates r3
    /// of the call.
    ///
    /// For a bitmap in the real mode region, it is also the logical
    /// partition address.
    ///
    /// Facts: `topic:lv1.uart.configure_step`.
    pub bitmap: u64,
}

/// Fields 1 and 2: the outlet id and the bitmap address.
impl LaneValue for VirtualUartIrq {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.outlet);
        lanes.lane(2, 0, self.bitmap);
    }
}

/// The state that the hypervisor holds for a configure step.
pub(crate) struct IrqState<'a> {
    /// The virtual UART's interrupt configuration.
    pub uart: &'a UartState,
    /// The objects of the partition's object table, whose ids the outlet
    /// must not take.
    pub objects: ObjectTable<'a>,
    /// The regions that `allocate_memory` created, for a bitmap that is
    /// outside the real mode region.
    pub memory: &'a MemoryState,
    /// The caller's real address space, which holds the bitmap.
    pub storage: &'a GuestMemory,
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what: unmodelled(what),
    })
}

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Whether the first byte of the bitmap at `address` and the byte after
/// its end are in one page of `region`, which holds `address`.
///
/// lv1 takes both offsets from the region's base, and the page size from
/// the region [OFW-4.93 lv1 a:0x2F290C-0x2F2944].
fn in_one_page(address: u64, region: &MemoryRegion) -> bool {
    let offset = address - region.lpar_address;
    let page = |byte: u64| byte >> region.page_size_exp;
    page(offset) == page(offset + VIRTUAL_UART_IRQ_BITMAP_BYTES)
}

/// Hypercall 166: gives the virtual UART an irq outlet, with its id in r4, and the bitmap at r3.
///
/// The answer clears r5 to r10 and writes the virtual UART's shadow to
/// the 32 bytes of the bitmap, as lv1 copies it there. The answer carries
/// the outlet with no connection, and the interrupt configuration. The
/// hypervisor keeps both. For a shadow with a set bit, lv1 gives the
/// outlet to the event function. The new outlet has no plug, so the
/// answer only marks the outlet's event as pending.
///
/// A call that fails one of lv1's checks gets lv1's own r3, with r4 to
/// r10 cleared. See [`CONFIGURE_VIRTUAL_UART_IRQ_NO_REGION_R3`] for the
/// checks and their order. CellGov answers the region checks for these
/// regions:
/// - the real mode region, whose base is 0. The kernel's call passes the
///   checks that read the region's own fields on the console, because lv1
///   gave it an outlet.
/// - each region that `allocate_memory` created. A bitmap whose first
///   byte and the byte after its end are in two pages of the region gets
///   [`CONFIGURE_VIRTUAL_UART_IRQ_PAGE_R3`].
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the region base that lv1 looks up for r3 is neither 0 nor the base of
///   a region that `allocate_memory` created;
/// - r3 is a real mode address, and no source gives the real mode size
///   for `firmware`;
/// - a real mode bitmap and its next byte are in two 4 KB pages, because
///   no source gives the page size of that region;
/// - no source gives the outlet id for the call's address at `firmware`;
/// - no source gives the object ids that are held before the kernel's
///   first port call at `firmware`;
/// - the hypervisor already holds a port, an irq outlet, a logical SPE or an
///   address space with that id;
/// - an object id below that id is free, so lv1 would give the call that
///   lower id; see [`ObjectTable::check_captured`];
/// - a destruct call released that id or a lower id;
/// - no storage holds the bitmap.
///
/// Facts: `hcall:configure_virtual_uart_irq`, `topic:lv1.uart.configure_step`,
/// `topic:lv1.uart.allocated_region`.
pub(crate) fn configure_irq(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &IrqState<'_>,
) -> HypercallDisposition {
    configure_irq_with(request, firmware, state, memory::real_mode_size)
}

/// The answer of [`configure_irq`], with `real_mode_size` as the source of the real mode size.
fn configure_irq_with(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &IrqState<'_>,
    real_mode_size: fn(&str) -> Option<u64>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| virtual_uart_irq_handler(fw).is_some()) else {
        return refuse(
            request,
            "a virtual UART interrupt call at a firmware whose lv1 handler is not read",
        );
    };
    let address = request.r(3);
    if address > VIRTUAL_UART_IRQ_ADDRESS_MAX {
        return lv1_answer(CONFIGURE_VIRTUAL_UART_IRQ_NO_REGION_R3);
    }
    let check = buffer::check(
        firmware,
        state.memory.regions(),
        address,
        VIRTUAL_UART_IRQ_BITMAP_BYTES,
        real_mode_size,
    );
    let region =
        match check {
            BufferCheck::Held(region) => region,
            BufferCheck::NoRegion => return lv1_answer(CONFIGURE_VIRTUAL_UART_IRQ_NO_REGION_R3),
            BufferCheck::TooFewBytes => return lv1_answer(CONFIGURE_VIRTUAL_UART_IRQ_REGION_R3),
            BufferCheck::RealModeSizeUnknown => {
                return refuse(
                    request,
                    "a virtual UART bitmap at a firmware with an unknown real mode size",
                )
            }
            BufferCheck::RegionNotHeld => return refuse(
                request,
                "a virtual UART bitmap in neither the partition's real mode region nor a region \
                 that allocate_memory created",
            ),
        };
    match region {
        BufferRegion::RealMode if !virtual_uart_irq_bitmap_in_small_page(address) => {
            return refuse(
                request,
                "a virtual UART bitmap across a 4 KB page with an unknown region page size",
            );
        }
        BufferRegion::Allocated(region) if !in_one_page(address, &region) => {
            return lv1_answer(CONFIGURE_VIRTUAL_UART_IRQ_PAGE_R3);
        }
        BufferRegion::RealMode | BufferRegion::Allocated(_) => {}
    }
    if state.uart.irq().is_some() {
        return lv1_answer(CONFIGURE_VIRTUAL_UART_IRQ_CONFIGURED_R3);
    }
    let Some(outlet) = game_os_virtual_uart_outlet(firmware, request.pc) else {
        return refuse(
            request,
            "a virtual UART interrupt call with an unknown outlet id for its address",
        );
    };
    // UART outlets share the hypervisor's object id table.
    // Facts: `topic:lv1.uart.configure_step`.
    match state.objects.check_captured(firmware, outlet) {
        Ok(()) => {}
        Err(CapturedIdRefusal::NoHeldIdSource) => {
            return refuse(
                request,
                "a virtual UART interrupt call at a firmware with unknown held object ids",
            )
        }
        Err(CapturedIdRefusal::Held) => {
            return refuse(
                request,
                "a virtual UART interrupt call whose outlet id the hypervisor already holds",
            )
        }
        Err(CapturedIdRefusal::LowerFree) => {
            return refuse(
                request,
                "a virtual UART interrupt call while a lower object id is free, so lv1 would give it that id",
            )
        }
        Err(CapturedIdRefusal::Released) => {
            return refuse(
                request,
                "a virtual UART interrupt call at or above a released object id, which lv1 frees at an unknown time",
            )
        }
    }
    let range = buffer::real_address(state.memory, region, address)
        .and_then(|real| ByteRange::new(GuestAddr::new(real), VIRTUAL_UART_IRQ_BITMAP_BYTES))
        .filter(|range| state.storage.holds(range.start().raw(), range.length()));
    let Some(range) = range else {
        return refuse(
            request,
            "a virtual UART bitmap that CellGov holds no storage for",
        );
    };
    let shadow = state.uart.shadow();
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [outlet]);
    answer.effects.push(Effect::SharedWriteIntent {
        range,
        bytes: WritePayload::new(shadow.iter().flat_map(|d| d.to_be_bytes()).collect()),
        source: request.unit,
        source_time: request.tick,
    });
    answer.push_change(InterruptChange::OutletConstructed(EventReceivePort::new(
        outlet,
    )));
    // lv1 gives the outlet to the event function while the count of set
    // shadow bits is above 0 [OFW-4.93 lv1 a:0x2F16F4-0x2F1708].
    if shadow != [0; UART_SHADOW_DOUBLEWORDS] {
        answer.push_change(InterruptChange::EventPending(outlet));
    }
    answer.push_change(UartChange::IrqConfigured(VirtualUartIrq {
        outlet,
        bitmap: range.start().raw(),
    }));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/irq_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/irq_allocated_region_tests.rs"]
mod allocated_region_tests;

#[cfg(test)]
#[path = "tests/irq_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/irq_shadow_tests.rs"]
mod shadow_tests;

#[cfg(test)]
#[path = "tests/irq_real_mode_size_tests.rs"]
mod real_mode_size_tests;

#[cfg(test)]
#[path = "tests/irq_lower_id_tests.rs"]
mod lower_id_tests;
