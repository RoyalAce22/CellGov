//! The logical console: the guest TTY sink that hypercalls 105 to 107,
//! 109 and 231 reach.
//!
//! CellGov's console holds no buffer. A send gives the sink the bytes it
//! takes at once, so a flush has nothing left to move. The console takes bytes
//! for any console id.
//!
//! The answers are the ones lv1 gives with its console gate off, as on
//! the reference console; see [`cellgov_ps3_abi::lv1::console`]. With the
//! gate off, lv1 keeps no console state, so no call here keeps state.
//! The sink is CellGov's own: lv1 drops the bytes of a send.
//!
//! Facts: `docs/reference/facts/lv1/partition.md`, sections
//! `comm_dev_logical_console_construct`, `comm_dev_logical_console_send`,
//! `comm_dev_logical_console_flush`, `comm_dev_logical_console_destruct`
//! and `comm_dev_logical_console_try_flush`.

use cellgov_ps3_abi::lv1::call::{
    LOGICAL_CONSOLE_CONSTRUCT, LOGICAL_CONSOLE_DESTRUCT, LOGICAL_CONSOLE_FLUSH,
    LOGICAL_CONSOLE_SEND, LOGICAL_CONSOLE_SEND_MAX, LOGICAL_CONSOLE_TRY_FLUSH,
};
use cellgov_ps3_abi::lv1::console::console_gate_off;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use crate::answer::{ConsoleWrite, HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers. The call table names 105 to 109
/// only `undocumented_function_N`, so each takes the name psdevwiki
/// gives it [PS3DEVWIKI-HV-SYSCALLS s:HV_Syscalls]. The call table does
/// not list 231, so 231 takes CellGov's name.
pub(crate) const HYPERCALLS: &[Hypercall] = &[
    Hypercall {
        number: LOGICAL_CONSOLE_CONSTRUCT,
        name: "comm_dev_logical_console_construct",
        cost: None,
        handler: |request, input| construct(request, input.firmware),
    },
    Hypercall {
        number: LOGICAL_CONSOLE_DESTRUCT,
        name: "comm_dev_logical_console_destruct",
        cost: None,
        handler: |request, input| destruct(request, input.firmware),
    },
    Hypercall {
        number: LOGICAL_CONSOLE_SEND,
        name: "comm_dev_logical_console_send",
        cost: None,
        handler: |request, input| send(request, input.firmware),
    },
    Hypercall {
        number: LOGICAL_CONSOLE_FLUSH,
        name: "comm_dev_logical_console_flush",
        cost: None,
        handler: |request, input| flush(request, input.firmware),
    },
    Hypercall {
        number: LOGICAL_CONSOLE_TRY_FLUSH,
        name: "comm_dev_logical_console_try_flush",
        cost: None,
        handler: |request, input| try_flush(request, input.firmware),
    },
];

/// Hypercall 105: with the gate off, lv1 puts 0 in r3 for any input and
/// does nothing else [OFW-4.93 lv1 a:0x312800-0x312814].
///
/// r4 to r10 get 0, as for 106. The call is a refusal at a firmware where
/// no console capture shows the gate off.
pub(crate) fn construct(
    request: &HypercallRequest,
    firmware: Option<&str>,
) -> HypercallDisposition {
    gate_off_status(
        request,
        firmware,
        "a console construct at a firmware whose console gate no capture gives",
    )
}

/// Hypercall 107: with the gate off, lv1 puts 0 in r3 and the count from
/// r4 in r4 for any count, and moves no byte
/// [OFW-4.93 lv1 a:0x312FA8-0x312FB4].
///
/// r5 to r10 get 0, as for 106. The sink takes the first r4 bytes of r5
/// to r8, and at most the [`LOGICAL_CONSOLE_SEND_MAX`] bytes that they
/// hold. It records the count, and it adds no byte past those.
///
/// The call is a refusal at a firmware where no console capture shows the
/// gate off.
pub(crate) fn send(request: &HypercallRequest, firmware: Option<&str>) -> HypercallDisposition {
    if let Some(refused) = gate_refusal(
        request,
        firmware,
        "a console send at a firmware whose console gate no capture gives",
    ) {
        return refused;
    }
    let count = request.r(4);
    let len = u8::try_from(count).map_or(SEND_MAX_LEN, |n| n.min(SEND_MAX_LEN));
    let mut data = [0u8; LOGICAL_CONSOLE_SEND_MAX];
    for (chunk, reg) in data.as_chunks_mut::<8>().0.iter_mut().zip(5..=8) {
        chunk.copy_from_slice(&request.r(reg).to_be_bytes());
    }
    let mut answer = HypercallAnswer::success([count]);
    answer.console = Some(ConsoleWrite {
        console: request.r(3),
        count,
        data,
        len,
    });
    HypercallDisposition::Answered(answer)
}

const SEND_MAX_LEN: u8 = LOGICAL_CONSOLE_SEND_MAX as u8;
const _: () = assert!(LOGICAL_CONSOLE_SEND_MAX <= u8::MAX as usize);

/// Hypercall 109: with the gate off, lv1 puts 0 in r3 for any console id
/// and does nothing else [OFW-4.93 lv1 a:0x313314-0x313320].
///
/// r4 to r10 get 0, as for 106. The call is a refusal at a firmware where
/// no console capture shows the gate off.
pub(crate) fn flush(request: &HypercallRequest, firmware: Option<&str>) -> HypercallDisposition {
    gate_off_status(
        request,
        firmware,
        "a console flush at a firmware whose console gate no capture gives",
    )
}

/// Hypercall 106: with the gate off, lv1 puts 0 in r3 for any console id
/// and does nothing else.
///
/// r4 to r10 get 0: lv1 leaves data from its own stack there, and
/// CellGov does not model that data. The kernel reads r3 alone.
///
/// The call is a refusal at a firmware where no console capture shows the
/// gate off.
pub(crate) fn destruct(request: &HypercallRequest, firmware: Option<&str>) -> HypercallDisposition {
    gate_off_status(
        request,
        firmware,
        "a console destruct at a firmware whose console gate no capture gives",
    )
}

/// Hypercall 231: with the gate off, lv1 puts 0 in r3 for any console id
/// and does nothing else; see [`cellgov_ps3_abi::lv1::console_try_flush`].
///
/// r4 to r10 get 0, as for 106. The call is a refusal at a firmware where
/// no console capture shows the gate off.
pub(crate) fn try_flush(
    request: &HypercallRequest,
    firmware: Option<&str>,
) -> HypercallDisposition {
    gate_off_status(
        request,
        firmware,
        "a console try-flush at a firmware whose console gate no capture gives",
    )
}

/// The answer 0 in r3 and in r4 to r10 when a console capture shows the
/// gate off at `firmware`, and otherwise the refusal `what`.
fn gate_off_status(
    request: &HypercallRequest,
    firmware: Option<&str>,
    what: &'static str,
) -> HypercallDisposition {
    gate_refusal(request, firmware, what).unwrap_or_else(|| {
        HypercallDisposition::Answered(HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []))
    })
}

/// The refusal `what` when no console capture shows the gate off at
/// `firmware`, and otherwise `None`.
fn gate_refusal(
    request: &HypercallRequest,
    firmware: Option<&str>,
    what: &'static str,
) -> Option<HypercallDisposition> {
    if firmware.is_some_and(console_gate_off) {
        return None;
    }
    Some(HypercallDisposition::Refused(
        HypercallRefusal::UnmodelledInput {
            number: request.number,
            unit: request.unit,
            pc: request.pc,
            what,
        },
    ))
}

#[cfg(test)]
#[path = "tests/console_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/console_destruct_tests.rs"]
mod destruct_tests;

#[cfg(test)]
#[path = "tests/console_lv2_console_object_tests.rs"]
mod console_object_tests;
