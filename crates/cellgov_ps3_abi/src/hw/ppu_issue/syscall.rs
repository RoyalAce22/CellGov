//! The LV2 round trips of an `sc`: the timed calls, their outcomes and
//! the resumed calls.

use crate::lv2::{errno, memory, syscall};

/// The cycles from an `sc` to the earliest issue of the instruction
/// after it: the LV2 round trip of `sys_time_get_timebase_frequency`,
/// the cheapest call.
///
/// The value comes from the `ppu_issue_timing` capture. Each capture of
/// LV2 calls also times a loop of this call. Its other entries exclude the
/// cycles that loop runs past this round trip.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The system call path`.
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
/// An untimed call can cost more than this round trip.
pub const PPU_SYSCALL_UNTIMED_ROUND_TRIP_CYCLES: u64 = 6040;

/// The round trip of each call that a capture times, as `(syscall number,
/// cycles)`: the cycles from the `sc` to the earliest issue of the
/// instruction after it.
///
/// The captures are `ppu_lv2_call_cost`, `ppu_lv2_call_paths`,
/// `ppu_lv2_call_untimed`, `ppu_lv2_call_lifecycle` and
/// `ppu_lv2_call_heavy`. An entry is one of:
///
/// - its loop's fastest run, less the cycles that the rest of the loop
///   takes beside the cheapest call's round trip;
/// - for a PRX module, thread or memory call, its lower median sample,
///   less the cycles that the cheapest call's median sample takes over
///   its round trip.
///
/// The PRX module entries are those of libadec.sprx. A start or a stop
/// entry is the mean of its two phases. The `sys_memory_allocate` and
/// `sys_memory_free` entries are those of a 1 MiB block.
/// [`ppu_syscall_success_round_trip_cycles`] times a successful
/// `sys_memory_allocate` by its size. A refused one takes the 1 MiB entry.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The system call path`.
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
/// The value is the line through the 1 MiB and 16 MiB samples of the
/// `ppu_lv2_call_sizes` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The system call path`.
pub const PPU_MEMORY_ALLOCATE_1M_PAGE_CYCLES: (u64, u64) = (48700, 1_444_989);

/// The round trip of `sys_memory_allocate` with 64 KiB pages, as
/// `(cycles for any size, cycles for each MiB)`.
///
/// The value is the line through the 64 KiB and 4 MiB samples of the
/// `ppu_lv2_call_sizes` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The system call path`.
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
/// instruction after the wait's `sc`. An entry excludes the sibling share
/// that the other thread adds. The values come from the
/// `ppu_lv2_call_contended` and `ppu_lv2_call_woken_forms` captures.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `Blocked and resumed system calls`.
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
/// The value comes from the `ppu_lv2_call_contended` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `Blocked and resumed system calls`.
pub const PPU_SYSCALL_SWITCHED_YIELD_ROUND_TRIP_CYCLES: u64 = 3289;

/// The cycles a preempted thread waits before its next instruction issues.
///
/// A higher-priority thread takes the hardware thread of a preempted
/// thread. The wait runs from the cycle the preempted thread gets a
/// hardware thread again.
///
/// The value comes from the `ppu_lv2_call_preempted_forms` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `Blocked and resumed system calls`.
pub const PPU_PREEMPTED_RESUME_CYCLES: u64 = 7100;

/// The round trip of each cancelled wait, as `(syscall number, cycles)`.
///
/// A cancelled wait blocks and then returns `CELL_ECANCELED`. No LV2 call
/// cancels a semaphore wait. The values come from the
/// `ppu_lv2_call_preempted_forms` and `ppu_lv2_call_wait_ends` captures.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `Blocked and resumed system calls`.
pub const PPU_SYSCALL_CANCELLED_ROUND_TRIPS: [(u64, u64); 2] = [
    (syscall::EVENT_FLAG_WAIT, 19692),
    (syscall::EVENT_QUEUE_RECEIVE, 20625),
];

/// The round trip of each timed-out wait, as `(syscall number, cycles)`.
///
/// A timed-out wait blocks and then returns `CELL_ETIMEDOUT`. The trip
/// runs from the timeout's deadline. The values come from the
/// `ppu_lv2_call_wait_ends` capture.
///
/// A wait with a timeout of 2 us or less returns sooner than its timeout
/// plus this trip.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `Blocked and resumed system calls`.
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
/// Each entry is its loop's fastest run, less the cycles that the rest of
/// that probe's loop takes beside the cheapest call's round trip. The
/// three entries of `ppu_lv2_call_refusals` can sit up to 114 cycles
/// above those of `ppu_lv2_call_paths`.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `Refused system calls`.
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
/// Each entry is its loop's fastest run, less the cycles that the rest of
/// that probe's loop takes beside the cheapest call's round trip.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `Refused system calls`.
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
/// Each entry is its loop's fastest run, less the cycles that the rest of
/// that probe's loop takes beside the cheapest call's round trip.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `Refused system calls`.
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
