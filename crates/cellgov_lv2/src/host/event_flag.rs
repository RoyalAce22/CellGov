//! LV2 dispatch for event flags.
//!
//! A FIFO flag wakes its waiters in park order; a priority flag wakes
//! them by thread priority, and in park order among equal priorities.
//! A waiter names a bit pattern, an AND or OR match rule, and whether
//! a match clears its pattern. `set` delivers the observed bit pattern
//! through each woken waiter's recorded
//! `result_ptr`; a missing thread-table entry discards its wake.
//!
//! The console captures of `tests/micro/lv2/lv2_event_flag_answers` and
//! `tests/micro/lv2/lv2_event_flag_wake_order` pin the refusal codes
//! for a null pointer, an all-zero attribute block, a bad mode, an
//! unmet trywait and a dead id on every call but wait and trywait, the
//! set / clear arithmetic, both wake orders and the count cancel
//! reports. Neither presents two faults at once.
//! The console capture of `tests/micro/lv2/lv2_event_flag_check_order`
//! does: wait and trywait check the id before the mode. The console
//! capture of `tests/micro/lv2/lv2_destroy_parked` settles destroy's
//! `CELL_EBUSY` with a parked waiter, who stays parked.
//! The console captures of `tests/micro/lv2/lv2_event_flag_wake_ties`
//! and `tests/micro/lv2/lv2_event_flag_wake_negative` pin the park-order
//! tie-break, the rank by the priority at the time of the set, and a
//! negative priority as the most urgent. The console capture of
//! `tests/micro/lv2/lv2_event_flag_single_waiter` pins EPERM for a
//! second wait on a single-waiter flag. The capture of
//! `tests/micro/lv2/lv2_event_flag_single_waiter_match` pins that a
//! pattern the flag holds matches first, and that the refusal stores 0
//! through the result pointer.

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
    /// Decode a `sys_event_flag_wait` mode register; `None` when either
    /// nibble of its low word is out of range, both clear bits included.
    /// The high word does not change the mode.
    ///
    /// [`CLEAR_ALL`] clears every bit of the flag on a match, where
    /// [`CLEAR`] clears only the waited bits. The console capture of
    /// `tests/micro/lv2/lv2_event_flag_clear_all` shows the `CLEAR_ALL`
    /// arms, and EINVAL for the two clear bits together.
    ///
    /// [`CLEAR`]: cellgov_ps3_abi::lv2::sync::event_flag_wait_mode::CLEAR
    /// [`CLEAR_ALL`]: cellgov_ps3_abi::lv2::sync::event_flag_wait_mode::CLEAR_ALL
    fn decode_event_flag_mode(raw: u64) -> Option<crate::ppu_thread::EventFlagWaitMode> {
        use crate::ppu_thread::EventFlagWaitMode as Mode;
        use cellgov_ps3_abi::lv2::sync::event_flag_wait_mode as wait_mode;
        // Wait and trywait both clear the high word of the mode register
        // before the decode [OFW-4.93 lv2_kernel a:0x80000000000348C8]
        // [OFW-4.93 lv2_kernel a:0x8000000000034724].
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
        // The console capture of tests/micro/lv2/lv2_sync_attr_values creates
        // an event flag for the two pshared enumerants alone.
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
        // Every non-park exit stores through a non-null result
        // pointer: an error exit stores 0, and only a satisfied wait
        // stores the observed pattern.
        let mode = match self.event_flag_poll(id, bits, mode_raw) {
            Ok(mode) => mode,
            Err(answer) => return answer.dispatch(result_ptr, requester, tick),
        };
        // A finite timeout parks like any wait; the runtime's
        // timer-wake queue expires it with ETIMEDOUT at the deadline.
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
                // Host-side refusal, but the store-result contract
                // above covers every non-park exit, so this one zeroes
                // the result too.
                return flag_refusal(errno::CELL_EFAULT.into(), result_ptr, requester, tick);
            }
            Err(crate::sync_primitives::EventFlagEnqueueError::SingleWaiterTaken) => {
                return flag_refusal(errno::CELL_EPERM.into(), result_ptr, requester, tick);
            }
        }
        // The park stores nothing: the result word keeps its old value
        // until the wake. The console capture of
        // tests/micro/lv2/lv2_event_flag_park_result shows this.
        Lv2Dispatch::Block {
            reason: crate::dispatch::Lv2BlockReason::EventFlag { id },
            pending: PendingResponse::EventFlagWake {
                result_ptr,
                observed: 0,
            },
            effects: vec![],
        }
    }

    /// The part of a wait that does not park: the id and mode checks and
    /// one match attempt.
    ///
    /// Returns the decoded mode when the pattern does not match yet, and
    /// otherwise the call's answer: ESRCH, EINVAL, or the match with its
    /// observed pattern. The id comes before the mode, so an unknown id
    /// answers ESRCH whatever the mode; the console capture of
    /// tests/micro/lv2/lv2_event_flag_check_order shows this order.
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
        // Every exit stores through a non-null result pointer:
        // EINVAL, ESRCH, and the no-match EBUSY all store 0; only a
        // match stores the observed pattern.
        let answer = match self.event_flag_poll(id, bits, mode_raw) {
            Ok(_) => FlagAnswer::refusal(errno::CELL_EBUSY.into()),
            Err(answer) => answer,
        };
        answer.dispatch(result_ptr, requester, tick)
    }

    pub(super) fn dispatch_event_flag_set(&mut self, id: u32, bits: u64) -> Lv2Dispatch {
        let threads = &self.state.ppu_threads;
        // `attrs.priority` holds the signed priority bit for bit: a root
        // process may set -512..-1, the most urgent. Read it back signed,
        // as the PPE placement ranks it. A waiter with no thread-table
        // entry sorts last; its wake is discarded below.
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
        // A set whose wakers all fail to resolve still answers through
        // the wake path, with no unit to wake.
        wake_and_return(self.collect_wakes("event_flag_set.waker", woken), vec![])
    }

    /// `sys_event_flag_clear` (118).
    ///
    /// The flag keeps only the bits `bits` names; no waiter wakes.
    pub(super) fn dispatch_event_flag_clear(&mut self, id: u32, bits: u64) -> Lv2Dispatch {
        if !self.state.event_flags.clear_bits(id, bits) {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        Lv2Dispatch::immediate(0)
    }

    /// `sys_event_flag_cancel` (132): wakes every parked waiter with
    /// `CELL_ECANCELED` and reports the count through `num_ptr`.
    pub(super) fn dispatch_event_flag_cancel(
        &mut self,
        id: u32,
        num_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        // Pattern snapshot before the drain: a cancelled waiter
        // reports the captured pattern through its own result
        // pointer, alongside ECANCELED. Cancel also stores 0 through
        // a non-null num pointer on the ESRCH exit.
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
        // Each result_ptr was decoded from the WAITER's park-time
        // syscall, so it must resolve in the waiter's space; the
        // canceller's effects commit into the canceller's. Hence the
        // store rides the wake channel.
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

    /// `sys_event_flag_get` (139): writes the flag's current bits
    /// through `flags_ptr` as a big-endian u64.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` for an unknown id.
    /// - `CELL_EFAULT` for a null `flags_ptr`; the id gate fires first.
    pub(super) fn dispatch_event_flag_get(
        &mut self,
        id: u32,
        flags_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        // An unknown id stores 0 through a non-null value pointer, as the
        // console capture of `tests/micro/lv2/lv2_event_flag_answers`
        // shows.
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

/// A wait or trywait answer that does not park: the return code and
/// the pattern the call stores as its result.
struct FlagAnswer {
    code: u64,
    observed: u64,
}

impl FlagAnswer {
    /// A refusal: `code`, with 0 stored as the result.
    fn refusal(code: u64) -> Self {
        Self { code, observed: 0 }
    }

    /// The dispatch that returns the code and stores the pattern
    /// through `result_ptr`.
    fn dispatch(self, result_ptr: u32, requester: UnitId, tick: GuestTicks) -> Lv2Dispatch {
        Lv2Dispatch::Immediate {
            code: self.code,
            effects: event_flag_result_write(result_ptr, self.observed, requester, tick),
        }
    }
}

/// A wait, trywait or get that returns `code` and stores 0 as the result.
fn flag_refusal(code: u64, result_ptr: u32, requester: UnitId, tick: GuestTicks) -> Lv2Dispatch {
    FlagAnswer::refusal(code).dispatch(result_ptr, requester, tick)
}

/// The observed-pattern write for a satisfied wait/trywait.
///
/// A null result pointer is legal: the caller passes 0 when it does
/// not want the pattern back, and the host stores nothing. The console
/// capture of `tests/micro/lv2/lv2_event_flag_answers` shows a wait
/// and a trywait that pass 0 and are met at once: each returns
/// CELL_OK.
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

/// The cancelled-waiter count write for `sys_event_flag_cancel`.
///
/// A null num pointer is legal: the caller passes 0 when it does not
/// want the woken-thread count back, and nothing is stored. The ESRCH
/// exit writes 0 through a non-null one.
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
