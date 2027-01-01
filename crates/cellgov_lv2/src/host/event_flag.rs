//! LV2 dispatch for event flags. The flag protocol selects FIFO or priority wake order.
//! Priority order uses each waiter's current signed priority and breaks ties in park order.
//! Only wait and trywait have a captured check order.
//!
//! Facts: `topic:lv2.event_flag.host_dispatch`.

use cellgov_diag::{Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::process::SYS_EVENT_FLAG_OBJECT;

use crate::dispatch::{Lv2Dispatch, PendingResponse};
use crate::host::diagnostics::{wake_and_return, wake_or_ok};
use crate::host::guest_struct::GuestStruct;
use crate::host::{Lv2Host, Lv2Runtime};
use crate::sync_primitives::{EventFlagWaiterType, EventFlagWakeOrder};
use cellgov_time::GuestTicks;

impl Lv2Host {
    /// Decodes the low 32 bits of the wait mode register.
    ///
    /// The function returns `None` if either mode nibble is invalid.
    ///
    /// Facts: `lv2.event_flag.wait_mode_word`, `lv2.event_flag.trywait_mode_word`, `lv2.event_flag.clear_all_match`, `lv2.event_flag.clear_bits_conflict`.
    fn decode_event_flag_mode(raw: u64) -> Option<crate::ppu_thread::EventFlagWaitMode> {
        use crate::ppu_thread::EventFlagWaitMode as Mode;
        use cellgov_ps3_abi::lv2::sync::event_flag_wait_mode as wait_mode;
        let raw = raw as u32;
        let or_match = match raw & wait_mode::MATCH_MASK {
            wait_mode::AND => false,
            wait_mode::OR => true,
            _ => return None,
        };
        Some(match (or_match, raw & wait_mode::CLEAR_MASK) {
            (false, 0) => Mode::AndNoClear,
            (false, wait_mode::CLEAR) => Mode::AndClear,
            (false, wait_mode::CLEAR_ALL) => Mode::AndClearAll,
            (true, 0) => Mode::OrNoClear,
            (true, wait_mode::CLEAR) => Mode::OrClear,
            (true, wait_mode::CLEAR_ALL) => Mode::OrClearAll,
            _ => return None,
        })
    }

    pub(super) fn dispatch_event_flag_create(
        &mut self,
        id_ptr: u32,
        attr_ptr: u32,
        init: u64,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if id_ptr == 0 || attr_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        use cellgov_ps3_abi::lv2::sync::event_flag_attribute as attr_layout;
        let Some(attr) = GuestStruct::read(rt, attr_ptr as u64, attr_layout::SIZE as usize) else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        let protocol = attr.u32_at(attr_layout::PROTOCOL_OFFSET);
        let kind = attr.u32_at(attr_layout::TYPE_OFFSET);
        use cellgov_ps3_abi::lv2::sync::{
            SYS_SYNC_FIFO, SYS_SYNC_NOT_PROCESS_SHARED, SYS_SYNC_PRIORITY, SYS_SYNC_PROCESS_SHARED,
            SYS_SYNC_WAITER_MULTIPLE, SYS_SYNC_WAITER_SINGLE,
        };
        if protocol != SYS_SYNC_FIFO && protocol != SYS_SYNC_PRIORITY {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        // Facts: `lv2.event_flag.create_pshared_values`.
        let pshared = attr.u32_at(attr_layout::PSHARED_OFFSET);
        if pshared != SYS_SYNC_PROCESS_SHARED && pshared != SYS_SYNC_NOT_PROCESS_SHARED {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if kind != SYS_SYNC_WAITER_SINGLE && kind != SYS_SYNC_WAITER_MULTIPLE {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let Some(id) = self.alloc_id(requester, SYS_EVENT_FLAG_OBJECT) else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        let order = if protocol == SYS_SYNC_PRIORITY {
            EventFlagWakeOrder::Priority
        } else {
            EventFlagWakeOrder::Fifo
        };
        let waiter_type = if kind == SYS_SYNC_WAITER_SINGLE {
            EventFlagWaiterType::Single
        } else {
            EventFlagWaiterType::Multiple
        };
        if self
            .state
            .event_flags
            .create(id, init, order, waiter_type)
            .is_err()
        {
            self.release_id(id);
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        }
        if pshared == SYS_SYNC_PROCESS_SHARED {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "an event flag that processes share",
            ));
        }
        self.immediate_write_u32(id, id_ptr, requester, tick)
    }

    pub(super) fn dispatch_event_flag_destroy(&mut self, id: u32) -> Lv2Dispatch {
        let Some(entry) = self.state.event_flags.lookup(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if !entry.waiters().is_empty() {
            return Lv2Dispatch::immediate(errno::CELL_EBUSY.into());
        }
        self.state.event_flags.destroy(id);
        self.release_id(id);
        Lv2Dispatch::immediate(0)
    }

    pub(super) fn dispatch_event_flag_wait(
        &mut self,
        id: u32,
        bits: u64,
        mode_raw: u64,
        result_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let Some(caller) = self.state.ppu_threads.thread_id_for_unit(requester) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        let mode = match self.event_flag_poll(id, bits, mode_raw) {
            Ok(mode) => mode,
            Err(answer) => return answer.dispatch(result_ptr, requester, tick),
        };
        match self
            .state
            .event_flags
            .enqueue_waiter(id, caller, bits, mode, result_ptr)
        {
            Ok(()) => {}
            Err(crate::sync_primitives::EventFlagEnqueueError::UnknownId) => {
                return flag_refusal(errno::CELL_ESRCH.into(), result_ptr, requester, tick);
            }
            Err(crate::sync_primitives::EventFlagEnqueueError::DuplicateWaiter) => {
                return flag_refusal(errno::CELL_EFAULT.into(), result_ptr, requester, tick);
            }
            Err(crate::sync_primitives::EventFlagEnqueueError::SingleWaiterTaken) => {
                return flag_refusal(errno::CELL_EPERM.into(), result_ptr, requester, tick);
            }
        }
        // The result word retains its value until the waiter wakes.
        // Facts: `lv2.event_flag.park_result`.
        Lv2Dispatch::Block {
            reason: crate::dispatch::Lv2BlockReason::EventFlag { id },
            pending: PendingResponse::EventFlagWake {
                result_ptr,
                observed: 0,
            },
            effects: vec![],
        }
    }

    /// Returns the decoded mode if the caller still needs to wait.
    ///
    /// An unknown flag ID takes precedence over an invalid mode.
    ///
    /// Facts: `lv2.event_flag.wait_check_order`, `lv2.event_flag.trywait_check_order`.
    fn event_flag_poll(
        &mut self,
        id: u32,
        bits: u64,
        mode_raw: u64,
    ) -> Result<crate::ppu_thread::EventFlagWaitMode, FlagAnswer> {
        if self.state.event_flags.lookup(id).is_none() {
            return Err(FlagAnswer::refusal(errno::CELL_ESRCH.into()));
        }
        let Some(mode) = Self::decode_event_flag_mode(mode_raw) else {
            return Err(FlagAnswer::refusal(errno::CELL_EINVAL.into()));
        };
        match self.state.event_flags.try_wait(id, bits, mode) {
            None => Err(FlagAnswer::refusal(errno::CELL_ESRCH.into())),
            Some(crate::sync_primitives::EventFlagWait::Matched { observed }) => {
                Err(FlagAnswer { code: 0, observed })
            }
            Some(crate::sync_primitives::EventFlagWait::NoMatch) => Ok(mode),
        }
    }

    pub(super) fn dispatch_event_flag_trywait(
        &mut self,
        id: u32,
        bits: u64,
        mode_raw: u64,
        result_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let answer = match self.event_flag_poll(id, bits, mode_raw) {
            Ok(_) => FlagAnswer::refusal(errno::CELL_EBUSY.into()),
            Err(answer) => answer,
        };
        answer.dispatch(result_ptr, requester, tick)
    }

    pub(super) fn dispatch_event_flag_set(&mut self, id: u32, bits: u64) -> Lv2Dispatch {
        let threads = &self.state.ppu_threads;
        // Read the priority as signed so negative priorities rank before nonnegative priorities.
        // An unresolved waiter ranks last and cannot receive a wake.
        let priority_of = |t| {
            threads
                .get(t)
                .map_or(i32::MAX, |th| th.attrs.priority as i32)
        };
        let Some(woken) = self.state.event_flags.set_and_wake(id, bits, priority_of) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if woken.is_empty() {
            return Lv2Dispatch::immediate(0);
        }
        let woken = woken.into_iter().map(|wake| {
            let pending = PendingResponse::EventFlagWake {
                result_ptr: wake.result_ptr,
                observed: wake.observed,
            };
            (wake.thread, Some(pending))
        });
        wake_and_return(self.collect_wakes("event_flag_set.waker", woken), vec![])
    }

    /// Keeps the specified bits and leaves all waiters parked.
    pub(super) fn dispatch_event_flag_clear(&mut self, id: u32, bits: u64) -> Lv2Dispatch {
        if !self.state.event_flags.clear_bits(id, bits) {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        Lv2Dispatch::immediate(0)
    }

    /// Cancels every parked waiter with `CELL_ECANCELED` and writes the count through a non-null `num_ptr`.
    /// If the call returns `CELL_ESRCH`, it writes zero through a non-null `num_ptr`.
    pub(super) fn dispatch_event_flag_cancel(
        &mut self,
        id: u32,
        num_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        // Each cancelled waiter receives the same pattern snapshot through its result pointer.
        let Some(bits) = self.state.event_flags.lookup(id).map(|e| e.bits()) else {
            return Lv2Dispatch::Immediate {
                code: errno::CELL_ESRCH.into(),
                effects: event_flag_count_write(num_ptr, 0, requester, tick),
            };
        };
        let Some(waiters) = self.state.event_flags.cancel_waiters(id) else {
            return Lv2Dispatch::Immediate {
                code: errno::CELL_ESRCH.into(),
                effects: event_flag_count_write(num_ptr, 0, requester, tick),
            };
        };
        let count = waiters.len() as u32;
        // Send the result write with the wake so the runtime commits it in the waiter's address space.
        let waiters = waiters.into_iter().map(|w| {
            let pending = PendingResponse::EventFlagCancelWake {
                result_ptr: w.result_ptr,
                observed: bits,
            };
            (w.thread, Some(pending))
        });
        let woken = self.collect_wakes("event_flag_cancel.waker", waiters);
        let effects = event_flag_count_write(num_ptr, count, requester, tick);
        wake_or_ok(woken, effects)
    }

    /// Writes the flag's current bits as a big-endian u64.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` for an unknown ID. A non-null `flags_ptr` receives zero.
    /// - `CELL_EFAULT` for a null `flags_ptr` after the ID check.
    ///
    /// Facts: `lv2.event_flag.get_unknown_id_result`.
    pub(super) fn dispatch_event_flag_get(
        &mut self,
        id: u32,
        flags_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let Some(entry) = self.state.event_flags.lookup(id) else {
            return flag_refusal(errno::CELL_ESRCH.into(), flags_ptr, requester, tick);
        };
        if flags_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let bits = entry.bits();
        let write = Effect::shared_write(
            ByteRange::contiguous_u32(flags_ptr, 8),
            WritePayload::from_slice(&bits.to_be_bytes()),
            requester,
            tick,
        );
        Lv2Dispatch::Immediate {
            code: 0,
            effects: vec![write],
        }
    }
}

/// An immediate wait result. `observed` holds zero if there was no match.
struct FlagAnswer {
    code: u64,
    observed: u64,
}

impl FlagAnswer {
    fn refusal(code: u64) -> Self {
        Self { code, observed: 0 }
    }

    /// If `result_ptr` is nonzero, writes `observed` through it.
    fn dispatch(self, result_ptr: u32, requester: UnitId, tick: GuestTicks) -> Lv2Dispatch {
        Lv2Dispatch::Immediate {
            code: self.code,
            effects: event_flag_result_write(result_ptr, self.observed, requester, tick),
        }
    }
}

fn flag_refusal(code: u64, result_ptr: u32, requester: UnitId, tick: GuestTicks) -> Lv2Dispatch {
    FlagAnswer::refusal(code).dispatch(result_ptr, requester, tick)
}

/// A null result pointer is legal and produces no write.
///
/// Facts: `lv2.event_flag.wait_null_result`, `lv2.event_flag.trywait_null_result`.
fn event_flag_result_write(
    result_ptr: u32,
    observed: u64,
    requester: UnitId,
    tick: GuestTicks,
) -> Vec<Effect> {
    if result_ptr == 0 {
        return vec![];
    }
    vec![Effect::shared_write(
        ByteRange::contiguous_u32(result_ptr, 8),
        WritePayload::from_slice(&observed.to_be_bytes()),
        requester,
        tick,
    )]
}

/// A null `num_ptr` is legal and produces no write.
fn event_flag_count_write(
    num_ptr: u32,
    count: u32,
    requester: UnitId,
    tick: GuestTicks,
) -> Vec<Effect> {
    if num_ptr == 0 {
        return vec![];
    }
    vec![Effect::shared_write(
        ByteRange::contiguous_u32(num_ptr, 4),
        WritePayload::from_slice(&count.to_be_bytes()),
        requester,
        tick,
    )]
}

#[cfg(test)]
#[path = "tests/event_flag_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/event_flag_single_waiter_console_tests.rs"]
mod single_waiter_console_tests;

#[cfg(test)]
#[path = "tests/event_flag_park_result_console_tests.rs"]
mod park_result_console_tests;

#[cfg(test)]
#[path = "tests/event_flag_clear_all_tests.rs"]
mod clear_all_tests;

#[cfg(test)]
#[path = "tests/event_flag_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/event_flag_mode_high_word_console_tests.rs"]
mod mode_high_word_console_tests;

#[cfg(test)]
#[path = "tests/event_flag_priority_wake_tests.rs"]
mod priority_wake_tests;
