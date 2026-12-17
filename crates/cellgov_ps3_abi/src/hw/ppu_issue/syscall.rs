//! The LV2 round trips of an `sc`: the timed calls, their outcomes and
//! the resumed calls.

use crate::lv2::{errno, memory, syscall};

/// The cycles from an `sc` to the earliest issue of the instruction
/// after it: the LV2 round trip of `sys_time_get_timebase_frequency`,
/// the cheapest call.
///
/// The probe's loop of these calls takes 949 cycles per iteration. The
/// replay of that loop through the issue model takes the console's
/// cycles at this round trip. Each capture of LV2 calls also times a loop
/// of this call. Its other entries exclude the cycles that loop runs past
/// this round trip.
pub const PPU_SYSCALL_ROUND_TRIP_CYCLES: u64 = 929;

/// The round trip of an LV2 call that no capture times.
///
/// The value is the lower median of the success round trips in
/// [`PPU_SYSCALL_ROUND_TRIPS`]: `sys_semaphore_get_value`.
///
/// The calls no capture times include:
///
/// - the PRX module calls other than load, start, stop and unload;
/// - the mmapper calls;
/// - the file system calls;
/// - the waits the table lacks, when they do not block, such as an event
///   queue receive.
///
/// Each of these creates a kernel object, writes a result to guest memory
/// or switches threads. The timed calls that create a kernel object and
/// the timed waits that block take more than this median. Of the timed
/// calls that write a result, `sys_process_get_sdk_version` and
/// `sys_event_flag_get` take less. So an untimed call can cost more than
/// this round trip.
pub const PPU_SYSCALL_UNTIMED_ROUND_TRIP_CYCLES: u64 = 6040;

/// The round trip of each call the `ppu_lv2_call_cost` capture times,
/// as `(syscall number, cycles)`: the cycles from the `sc` to the
/// earliest issue of the instruction after it.
///
/// The probe makes 4096 uncontended calls a loop, five runs each. Each
/// entry is its loop's fastest run, less the 13 cycles the rest of the
/// loop takes beside `sys_time_get_timebase_frequency`'s round trip.
/// A call that writes a result to guest memory takes 5889 to 8956
/// cycles. A call on a semaphore, event flag or mutex that writes no
/// result takes 2161 to 2587, and `sys_ppu_thread_yield` with no other
/// thread runnable takes 1451.
///
/// The `ppu_lv2_call_paths` capture times `sys_process_getpid` and
/// `sys_memory_get_page_attribute` the same way. Each entry is its loop's
/// fastest run, less the 15 cycles the rest of that probe's loop takes
/// beside the cheapest call's round trip.
///
/// The `ppu_lv2_call_untimed` capture times eight more calls on their
/// success path with the same loop body. Each entry is its loop's fastest
/// run, less 41 cycles. A semaphore wait that does not block, a condition
/// signal with no waiter and `sys_process_getppid` take 2437 to 2781
/// cycles. The calls that write a result take 5362 to 9301.
///
/// The `ppu_lv2_call_lifecycle` capture creates and destroys 128 objects
/// of each synchronization class a run. Each entry is its loop's fastest
/// run, less the 18 cycles a create loop takes and the 15 a destroy loop
/// takes beside the cheapest call's round trip. A create takes 9833 to
/// 14097 cycles and a destroy 4736 to 5480.
///
/// The `ppu_lv2_call_heavy` capture times each PRX module, thread and
/// memory call alone, 32 times, between other kernel work. Each entry is
/// its call's lower median sample, less the 2511 cycles the cheapest
/// call's median sample takes over its round trip. A start and a stop
/// each make one call of the first phase and one of the second. Their
/// entries are the mean of the two phases. The module is libadec.sprx,
/// and the allocation is 1 MiB.
///
/// | call | cycles |
/// | --- | --- |
/// | `_sys_prx_start_module`, first phase | 1741649 |
/// | `_sys_prx_start_module`, second phase | 31929 |
/// | `_sys_prx_stop_module`, first phase | 31209 |
/// | `_sys_prx_stop_module`, second phase | 1155449 |
///
/// The `ppu_lv2_call_sizes` capture times the module calls on five
/// modules of 16526 to 973170 bytes, the same way. The calls do not follow
/// the module's size:
///
/// - A load takes 67172649 to 248357809 cycles. The smallest module,
///   libfiber.sprx, takes 116098049. libadec.sprx takes 2.5 times its
///   `ppu_lv2_call_heavy` load. That capture loads no other module
///   between its loads.
/// - A first start phase takes 284209 to 1749529 cycles, and a second
///   stop phase 189049 to 1238849. libadec.sprx is the slowest in both.
///
/// The table keeps the libadec.sprx entries.
///
/// The capture also times `sys_memory_free` on blocks of 64 KiB to
/// 16 MiB: 41129 to 601929 cycles, more as the block has more pages. The
/// call names only the block's address, so its entry is the 1 MiB block's.
/// [`ppu_syscall_success_round_trip_cycles`] times a successful
/// `sys_memory_allocate` by its size. A refused one keeps the 1 MiB entry.
pub const PPU_SYSCALL_ROUND_TRIPS: [(u64, u64); 43] = [
    (syscall::PROCESS_GETPID, 1129),
    (syscall::MEMORY_GET_PAGE_ATTRIBUTE, 8506),
    (syscall::TIME_GET_TIMEBASE_FREQUENCY, 929),
    (syscall::TIME_GET_CURRENT_TIME, 8956),
    (syscall::MEMORY_GET_USER_MEMORY_SIZE, 8298),
    (syscall::PPU_THREAD_YIELD, 1451),
    (syscall::SEMAPHORE_GET_VALUE, 6040),
    (syscall::SEMAPHORE_POST, 2473),
    (syscall::SEMAPHORE_TRY_WAIT, 2587),
    (syscall::EVENT_FLAG_GET, 5889),
    (syscall::EVENT_FLAG_SET, 2545),
    (syscall::EVENT_FLAG_CLEAR, 2474),
    (syscall::MUTEX_LOCK, 2302),
    (syscall::MUTEX_UNLOCK, 2161),
    (syscall::MUTEX_TRYLOCK, 2363),
    (syscall::EVENT_QUEUE_TRY_RECEIVE, 6391),
    (syscall::SEMAPHORE_WAIT, 2530),
    (syscall::EVENT_FLAG_WAIT, 6759),
    (syscall::EVENT_FLAG_TRY_WAIT, 6830),
    (syscall::COND_SIGNAL, 2437),
    (syscall::COND_SIGNAL_ALL, 2606),
    (syscall::PROCESS_GETPPID, 2781),
    (syscall::PROCESS_GET_SDK_VERSION, 5362),
    (syscall::TIME_GET_TIMEZONE, 9301),
    (syscall::LWMUTEX_CREATE, 9833),
    (syscall::LWMUTEX_DESTROY, 5185),
    (syscall::MUTEX_CREATE, 13125),
    (syscall::MUTEX_DESTROY, 5312),
    (syscall::SEMAPHORE_CREATE, 13229),
    (syscall::SEMAPHORE_DESTROY, 4816),
    (syscall::EVENT_FLAG_CREATE, 13048),
    (syscall::EVENT_FLAG_DESTROY, 4736),
    (syscall::COND_CREATE, 14097),
    (syscall::COND_DESTROY, 5480),
    (syscall::SYS_PRX_LOAD_MODULE, 26_665_329),
    (syscall::SYS_PRX_START_MODULE, 886_789),
    (syscall::SYS_PRX_STOP_MODULE, 593_329),
    (syscall::SYS_PRX_UNLOAD_MODULE, 108_609),
    (syscall::PPU_THREAD_CREATE, 255_169),
    (syscall::PPU_THREAD_START, 11809),
    (syscall::PPU_THREAD_JOIN, 9809),
    (syscall::MEMORY_ALLOCATE, 1_601_449),
    (syscall::MEMORY_FREE, 62169),
];

/// The round trip of the call `number` selects: its entry in
/// [`PPU_SYSCALL_ROUND_TRIPS`], or [`PPU_SYSCALL_UNTIMED_ROUND_TRIP_CYCLES`].
pub const fn ppu_syscall_round_trip_cycles(number: u64) -> u64 {
    let mut i = 0;
    while i < PPU_SYSCALL_ROUND_TRIPS.len() {
        if PPU_SYSCALL_ROUND_TRIPS[i].0 == number {
            return PPU_SYSCALL_ROUND_TRIPS[i].1;
        }
        i += 1;
    }
    PPU_SYSCALL_UNTIMED_ROUND_TRIP_CYCLES
}

/// The round trip of `sys_memory_allocate` with 1 MiB pages, as
/// `(cycles for any size, cycles for each MiB)`.
///
/// The `ppu_lv2_call_sizes` capture times allocations of 1, 4 and 16 MiB,
/// 16 rounds each, as the `ppu_lv2_call_heavy` capture times a call. The
/// lower median samples, less the 2431 cycles the cheapest call's median
/// sample takes over its round trip, are 1493689, 6036369 and 23168529
/// cycles. The line runs through the 1 MiB and 16 MiB samples and gives
/// the 4 MiB one 3.4% short.
pub const PPU_MEMORY_ALLOCATE_1M_PAGE_CYCLES: (u64, u64) = (48700, 1_444_989);

/// The round trip of `sys_memory_allocate` with 64 KiB pages, as
/// `(cycles for any size, cycles for each MiB)`.
///
/// The `ppu_lv2_call_sizes` capture times allocations of 64 KiB, 1 MiB and
/// 4 MiB the same way as [`PPU_MEMORY_ALLOCATE_1M_PAGE_CYCLES`]: 196409,
/// 1966809 and 7349929 cycles. The line runs through the 64 KiB and 4 MiB
/// samples and gives the 1 MiB one 3.4% short.
pub const PPU_MEMORY_ALLOCATE_64K_PAGE_CYCLES: (u64, u64) = (82861, 1_816_767);

/// The round trip of the call `number` on its success path, with `r3` and
/// `r4` its first two arguments.
///
/// `sys_memory_allocate` takes the round trip of its size `r3` from
/// [`PPU_MEMORY_ALLOCATE_64K_PAGE_CYCLES`] when `r4` names 64 KiB pages,
/// and from [`PPU_MEMORY_ALLOCATE_1M_PAGE_CYCLES`] otherwise. Every other
/// call takes [`ppu_syscall_round_trip_cycles`].
pub const fn ppu_syscall_success_round_trip_cycles(number: u64, r3: u64, r4: u64) -> u64 {
    if number != syscall::MEMORY_ALLOCATE {
        return ppu_syscall_round_trip_cycles(number);
    }
    // The page size the LV2 allocate handler accepts for these flags.
    let (base, per_mib) =
        if memory::page_size::granule_from_flags(r4) == memory::page_size::GRANULE_64K {
            PPU_MEMORY_ALLOCATE_64K_PAGE_CYCLES
        } else {
            PPU_MEMORY_ALLOCATE_1M_PAGE_CYCLES
        };
    // The size is a 32-bit `size_t`.
    base + per_mib * (r3 & 0xFFFF_FFFF) / (1 << 20)
}

/// The round trip of the call `number` with `r3` and `r4` its first two
/// arguments and `code` its committed return, if any.
///
/// A return other than 0 takes [`ppu_syscall_outcome_round_trip_cycles`].
/// A return of 0, or no committed return, takes
/// [`ppu_syscall_success_round_trip_cycles`]. The check compares the low
/// 32 bits of `code`.
pub fn ppu_syscall_call_round_trip_cycles(number: u64, code: Option<u64>, r3: u64, r4: u64) -> u64 {
    returned_round_trip(
        number,
        code,
        ppu_syscall_success_round_trip_cycles(number, r3, r4),
    )
}

/// The round trip of the call `number` that returned `code`, with
/// `success` its round trip on the success path.
fn returned_round_trip(number: u64, code: Option<u64>, success: u64) -> u64 {
    match code {
        Some(code) if code as u32 != 0 => ppu_syscall_outcome_round_trip_cycles(number, code),
        _ => success,
    }
}

/// The round trip of each timed wait that blocks, as `(syscall number, cycles)`.
///
/// Each entry is the cycles from the wake to the earliest issue of the
/// instruction after the wait's `sc`. The `ppu_lv2_call_contended` and
/// `ppu_lv2_call_woken_forms` captures time them.
///
/// Each capture times a handoff between two threads. The main thread
/// wakes a helper and then waits. The helper wakes the main thread and
/// then waits for the next round. CellGov's run of each probe through the
/// runtime takes the console's round at these trips. Each trip in that
/// run also takes the sibling share that the other thread adds. A round,
/// less the probe's own loop, takes these cycles on the console:
///
/// | wait | wake | round |
/// | --- | --- | --- |
/// | `sys_semaphore_wait` | `sys_semaphore_post` | 49624 |
/// | `sys_event_flag_wait` | `sys_event_flag_set` | 61096 |
/// | `sys_event_queue_receive` | `sys_event_port_send` | 58725 |
/// | `sys_cond_wait` | `sys_cond_signal` | 26076 |
///
/// A condition wait releases its mutex and locks it again before it
/// returns. Its round is the shortest. The second capture repeats the
/// semaphore handoff at 51680 cycles, within that loop's spread of 8619.
pub const PPU_SYSCALL_WOKEN_ROUND_TRIPS: [(u64, u64); 4] = [
    (syscall::SEMAPHORE_WAIT, 13818),
    (syscall::EVENT_FLAG_WAIT, 17015),
    (syscall::EVENT_QUEUE_RECEIVE, 16368),
    (syscall::COND_WAIT, 10483),
];

/// The round trip of a wait that blocked and that no capture times.
///
/// The value is the lower median of [`PPU_SYSCALL_WOKEN_ROUND_TRIPS`]:
/// the woken semaphore wait.
pub const PPU_SYSCALL_WOKEN_ROUND_TRIP_CYCLES: u64 = 13818;

/// The round trip of a `sys_ppu_thread_yield` that lost its hardware thread.
///
/// The trip runs from the cycle the thread gets a hardware thread again
/// to the earliest issue of the instruction after its `sc`.
///
/// The `ppu_lv2_call_contended` capture times a yield among three
/// threads of one priority on the two hardware threads. Each yield thus
/// loses its hardware thread. A yield takes 8887 cycles on the
/// console, less the probe's own loop. CellGov's run of the probe
/// through the runtime takes the console's cycles at this trip.
pub const PPU_SYSCALL_SWITCHED_YIELD_ROUND_TRIP_CYCLES: u64 = 3289;

/// The cycles a preempted thread waits before its next instruction issues.
///
/// A higher-priority thread takes the hardware thread of a preempted
/// thread. The wait runs from the cycle the preempted thread gets a
/// hardware thread again.
///
/// The `ppu_lv2_call_preempted_forms` capture times a loop of the
/// cheapest call beside a priority-500 thread that a spinner wakes every
/// 2000 time-base ticks. Each wake takes the loop's hardware thread and
/// costs the loop 21321 to 24514 cycles. CellGov's run of the probe
/// through the runtime takes the console's cycles at this wait.
pub const PPU_PREEMPTED_RESUME_CYCLES: u64 = 7100;

/// The round trip of each cancelled wait, as `(syscall number, cycles)`.
///
/// A cancelled wait blocks and then returns `CELL_ECANCELED`:
/// - The `ppu_lv2_call_preempted_forms` capture times an event flag
///   handoff that `sys_event_flag_cancel` answers. Its round takes 65854
///   cycles, 4725 over the same handoff that a set answers. CellGov's run
///   of the probe through the runtime takes the console's round at this
///   trip.
/// - The `ppu_lv2_call_wait_ends` capture times an event queue receive
///   that `sys_event_queue_destroy` with the force flag ends. The time
///   from the helper's `mftb` before the destroy to the receiver's `mftb`
///   after its return is 29199 cycles on average. CellGov's run of the
///   probe takes the console's average at this trip.
///
/// No LV2 call cancels a semaphore wait.
pub const PPU_SYSCALL_CANCELLED_ROUND_TRIPS: [(u64, u64); 2] = [
    (syscall::EVENT_FLAG_WAIT, 19692),
    (syscall::EVENT_QUEUE_RECEIVE, 20625),
];

/// The round trip of each timed-out wait, as `(syscall number, cycles)`.
///
/// A timed-out wait blocks and then returns `CELL_ETIMEDOUT`. The trip
/// runs from the timeout's deadline. The `ppu_lv2_call_wait_ends` capture
/// times each wait alone with timeouts of 1 to 1000 us. Two `mftb` reads
/// bracket each call. Each entry is the middle of three values from the
/// wait's lower median samples at the 6, 10 and 100 us timeouts. Each
/// value is a sample less its timeout, and less the cycles the bracket
/// adds beside the cheapest call's round trip.
///
/// A timeout of 2 us or less returns sooner than its timeout plus this
/// trip: a 1 us semaphore wait takes 14240 cycles in all. At 4 us each
/// wait takes more than its timeout, this trip and the bracket, by under
/// 5 percent.
pub const PPU_SYSCALL_TIMED_OUT_ROUND_TRIPS: [(u64, u64); 3] = [
    (syscall::SEMAPHORE_WAIT, 23289),
    (syscall::EVENT_FLAG_WAIT, 29729),
    (syscall::EVENT_QUEUE_RECEIVE, 24969),
];

/// The round trip of the call `number` when it returns after its thread left the PPE.
///
/// `code` is the call's committed return, if any. `preempted` is true
/// when the thread left only for a higher-priority thread. The round
/// trip is the first of these that applies:
/// - [`PPU_SYSCALL_SWITCHED_YIELD_ROUND_TRIP_CYCLES`] for a yield;
/// - for a preempted call, the round trip of a return `code` other than
///   0, or [`ppu_syscall_round_trip_cycles`] otherwise, plus
///   [`PPU_PREEMPTED_RESUME_CYCLES`];
/// - the call's entry in [`PPU_SYSCALL_CANCELLED_ROUND_TRIPS`] when it
///   returns `CELL_ECANCELED`;
/// - the call's entry in [`PPU_SYSCALL_TIMED_OUT_ROUND_TRIPS`] when it
///   returns `CELL_ETIMEDOUT`;
/// - the call's entry in [`PPU_SYSCALL_WOKEN_ROUND_TRIPS`];
/// - [`PPU_SYSCALL_WOKEN_ROUND_TRIP_CYCLES`].
///
/// The lookup compares the low 32 bits of `code`.
pub fn ppu_syscall_resumed_round_trip_cycles(
    number: u64,
    code: Option<u64>,
    preempted: bool,
) -> u64 {
    resumed_round_trip(
        number,
        code,
        preempted,
        ppu_syscall_round_trip_cycles(number),
    )
}

/// [`ppu_syscall_resumed_round_trip_cycles`] for a call with `r3` and `r4`
/// its first two arguments.
///
/// A preempted call that returns 0, or has no committed return, takes
/// [`ppu_syscall_success_round_trip_cycles`] for its arguments as its own
/// round trip.
pub fn ppu_syscall_resumed_call_round_trip_cycles(
    number: u64,
    code: Option<u64>,
    preempted: bool,
    r3: u64,
    r4: u64,
) -> u64 {
    let success = ppu_syscall_success_round_trip_cycles(number, r3, r4);
    resumed_round_trip(number, code, preempted, success)
}

/// The resumed round trip, with `success` the call's round trip on its
/// success path.
fn resumed_round_trip(number: u64, code: Option<u64>, preempted: bool, success: u64) -> u64 {
    if number == syscall::PPU_THREAD_YIELD {
        return PPU_SYSCALL_SWITCHED_YIELD_ROUND_TRIP_CYCLES;
    }
    if preempted {
        return returned_round_trip(number, code, success) + PPU_PREEMPTED_RESUME_CYCLES;
    }
    let ended: &[(u64, u64)] = match code.map(|code| code as u32) {
        Some(c) if c == errno::CELL_ECANCELED.code => &PPU_SYSCALL_CANCELLED_ROUND_TRIPS,
        Some(c) if c == errno::CELL_ETIMEDOUT.code => &PPU_SYSCALL_TIMED_OUT_ROUND_TRIPS,
        _ => &[],
    };
    ended
        .iter()
        .chain(&PPU_SYSCALL_WOKEN_ROUND_TRIPS)
        .find(|&&(n, _)| n == number)
        .map_or(PPU_SYSCALL_WOKEN_ROUND_TRIP_CYCLES, |&(_, cycles)| cycles)
}

/// The round trip of each call the `ppu_lv2_call_paths` and
/// `ppu_lv2_call_refusals` captures time on its error path, as
/// `(syscall number, cycles)`: each call names an object ID the kernel
/// never issued and returns ESRCH.
///
/// Each entry is its loop's fastest run, less the cycles the rest of
/// that probe's loop takes beside the cheapest call's round trip: 15 in
/// the first capture, 13 in the second. A call that takes no result
/// pointer refuses the ID in 1263 to 1473 cycles, about half its success
/// path. `sys_event_flag_get` and `sys_event_flag_trywait` take 5775 and
/// 5269, as many as a success that writes a result.
///
/// The second capture repeats the first's `sys_semaphore_post` loop and
/// times it 114 cycles slower, so its three entries can sit up to that
/// far above the first capture's.
pub const PPU_SYSCALL_ERROR_ROUND_TRIPS: [(u64, u64); 13] = [
    (syscall::SEMAPHORE_POST, 1269),
    (syscall::SEMAPHORE_GET_VALUE, 1276),
    (syscall::MUTEX_LOCK, 1358),
    (syscall::MUTEX_UNLOCK, 1352),
    (syscall::EVENT_FLAG_GET, 5775),
    (syscall::EVENT_FLAG_SET, 1371),
    (syscall::EVENT_FLAG_TRY_WAIT, 5269),
    (syscall::EVENT_QUEUE_TRY_RECEIVE, 1309),
    (syscall::COND_SIGNAL, 1263),
    (syscall::EVENT_PORT_SEND, 1275),
    (syscall::SEMAPHORE_TRY_WAIT, 1429),
    (syscall::EVENT_FLAG_CLEAR, 1415),
    (syscall::MUTEX_TRYLOCK, 1473),
];

/// The round trip of each call that finds its object and then refuses,
/// from the `ppu_lv2_call_live_errors` capture, as `(syscall number,
/// error code, cycles)`.
///
/// Each entry is its loop's fastest run, less the 20 cycles the rest of
/// that probe's loop takes beside the cheapest call's round trip. A
/// semaphore or mutex call refused after the lookup takes 2150 to 2475
/// cycles, 4 to 112 fewer than its success path. A post of a negative
/// count takes 2051, 422 fewer than a post that succeeds.
/// `sys_event_flag_trywait` whose bits do not match takes 6471, as many
/// as a call that writes a result.
pub const PPU_SYSCALL_LIVE_ERROR_ROUND_TRIPS: [(u64, u32, u64); 7] = [
    (syscall::SEMAPHORE_TRY_WAIT, errno::CELL_EBUSY.code, 2475),
    (syscall::SEMAPHORE_POST, errno::CELL_EBUSY.code, 2452),
    (syscall::SEMAPHORE_POST, errno::CELL_EINVAL.code, 2051),
    (syscall::MUTEX_LOCK, errno::CELL_EDEADLK.code, 2298),
    (syscall::MUTEX_TRYLOCK, errno::CELL_EDEADLK.code, 2302),
    (syscall::MUTEX_UNLOCK, errno::CELL_EPERM.code, 2150),
    (syscall::EVENT_FLAG_TRY_WAIT, errno::CELL_EBUSY.code, 6471),
];

/// The round trip of each call the `ppu_lv2_call_arg_refusals` capture
/// times, as `(syscall number, error code, cycles)`: five calls refused
/// for a null result pointer, and a mutex trylock refused because another
/// thread holds the mutex.
///
/// Each entry is its loop's fastest run, less the 17 cycles the rest of
/// that probe's loop takes beside the cheapest call's round trip. A call
/// refused for its result pointer takes 955 to 5425 cycles fewer than its
/// success path. The trylock takes 157 more than a trylock that succeeds,
/// and 218 more than one refused because the caller holds the mutex.
pub const PPU_SYSCALL_REFUSAL_ROUND_TRIPS: [(u64, u32, u64); 6] = [
    (
        syscall::TIME_GET_CURRENT_TIME,
        errno::CELL_EFAULT.code,
        3531,
    ),
    (
        syscall::MEMORY_GET_USER_MEMORY_SIZE,
        errno::CELL_EFAULT.code,
        6433,
    ),
    (syscall::SEMAPHORE_GET_VALUE, errno::CELL_EFAULT.code, 4526),
    (syscall::EVENT_FLAG_GET, errno::CELL_EFAULT.code, 4414),
    (
        syscall::EVENT_QUEUE_TRY_RECEIVE,
        errno::CELL_EFAULT.code,
        5436,
    ),
    (syscall::MUTEX_TRYLOCK, errno::CELL_EBUSY.code, 2520),
];

/// The round trip of the call `number` selects when it returns `code`.
///
/// An error with an entry in [`PPU_SYSCALL_LIVE_ERROR_ROUND_TRIPS`] or
/// [`PPU_SYSCALL_REFUSAL_ROUND_TRIPS`] takes that entry. ESRCH takes the
/// call's entry in [`PPU_SYSCALL_ERROR_ROUND_TRIPS`]. Any other return
/// takes [`ppu_syscall_round_trip_cycles`]. The lookup compares the low
/// 32 bits of `code`, because the kernel sign-extends an error into r3.
pub fn ppu_syscall_outcome_round_trip_cycles(number: u64, code: u64) -> u64 {
    let code = code as u32;
    if let Some(&(_, _, cycles)) = PPU_SYSCALL_LIVE_ERROR_ROUND_TRIPS
        .iter()
        .chain(&PPU_SYSCALL_REFUSAL_ROUND_TRIPS)
        .find(|&&(n, c, _)| n == number && c == code)
    {
        return cycles;
    }
    let refused_id = code == errno::CELL_ESRCH.code;
    PPU_SYSCALL_ERROR_ROUND_TRIPS
        .iter()
        .find(|&&(n, _)| refused_id && n == number)
        .map_or_else(
            || ppu_syscall_round_trip_cycles(number),
            |&(_, cycles)| cycles,
        )
}
