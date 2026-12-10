//! A semaphore created with a negative initial count keeps that count,
//! refuses trywait and parks a wait until posts raise it, as the
//! reference console does in the committed capture of the
//! `lv2_semaphore_negative_initial` probe. The post check also holds a
//! negative count under the largest maximum without overflow. A post
//! wakes a waiter parked on a negative count and leaves the count
//! there, as the capture of `lv2_semaphore_negative_initial_wake`
//! shows.

use super::*;
use crate::host::test_support::{
    console_payload, extract_write_u32, fake_runtime_with_valid_sync_attr, payload_u32,
    seed_primary_ppu, VALID_SYNC_ATTR_PTR,
};
use crate::request::Lv2Request;

const PROBE: &str = "lv2_semaphore_negative_initial";

const ID_PTR: u32 = 0x100;

const VALUE_PTR: u32 = 0x200;

/// One probe step after the create, in payload order.
#[derive(Clone, Copy, Debug)]
enum Step {
    GetValue,
    TryWait,
    TimedWait,
    Post(i32),
    Destroy,
}

const STEPS: [Step; 16] = [
    Step::GetValue,
    Step::TryWait,
    Step::GetValue,
    Step::TimedWait,
    Step::GetValue,
    Step::Post(1),
    Step::GetValue,
    Step::TryWait,
    Step::GetValue,
    Step::Post(2),
    Step::GetValue,
    Step::TryWait,
    Step::GetValue,
    Step::Post(4),
    Step::GetValue,
    Step::Destroy,
];

fn code_of(dispatch: &Lv2Dispatch) -> u32 {
    match dispatch {
        Lv2Dispatch::Immediate { code, .. } => *code as u32,
        other => panic!("expected Immediate, got {other:?}"),
    }
}

/// CellGov's `(return code, output word)` records, in payload order.
fn cellgov_records() -> Vec<(u32, u32)> {
    let rt = fake_runtime_with_valid_sync_attr(0x10000);
    let mut host = Lv2Host::new();
    let src = UnitId::new(0);
    seed_primary_ppu(&mut host, src);
    let created = host.dispatch(
        Lv2Request::SemaphoreCreate {
            id_ptr: ID_PTR,
            attr_ptr: VALID_SYNC_ATTR_PTR,
            initial: -1,
            max: 4,
        },
        src,
        &rt,
    );
    let Lv2Dispatch::Immediate { code: 0, effects } = &created else {
        panic!("create: expected Immediate(0), got {created:?}");
    };
    let id = extract_write_u32(&effects[0]);
    let mut records = vec![(0, 1)];
    for step in STEPS {
        let record = match step {
            Step::GetValue => {
                let r = host.dispatch(
                    Lv2Request::SemaphoreGetValue {
                        id,
                        out_ptr: VALUE_PTR,
                    },
                    src,
                    &rt,
                );
                let Lv2Dispatch::Immediate { code: 0, effects } = &r else {
                    panic!("get_value: expected Immediate(0), got {r:?}");
                };
                (0, extract_write_u32(&effects[0]))
            }
            Step::TryWait => {
                let r = host.dispatch(Lv2Request::SemaphoreTryWait { id }, src, &rt);
                (code_of(&r), 0)
            }
            Step::TimedWait => {
                // The wait parks; the runtime's timer then expires it.
                let r = host.dispatch(Lv2Request::SemaphoreWait { id, timeout: 1000 }, src, &rt);
                let Lv2Dispatch::Block { reason, .. } = r else {
                    panic!("timed wait: expected Block, got {r:?}");
                };
                let expired = host.expire_wait(reason, src, GuestTicks::ZERO);
                let [(unit, PendingResponse::ReturnCode { code })] =
                    expired.response_updates.as_slice()
                else {
                    panic!("timed wait: one return code, got {expired:?}");
                };
                assert_eq!(*unit, src);
                (*code as u32, 0)
            }
            Step::Post(val) => {
                let r = host.dispatch(Lv2Request::SemaphorePost { id, val }, src, &rt);
                (code_of(&r), 0)
            }
            Step::Destroy => {
                let r = host.dispatch(Lv2Request::SemaphoreDestroy { id }, src, &rt);
                (code_of(&r), 0)
            }
        };
        records.push(record);
    }
    records
}

#[test]
fn a_semaphore_with_a_negative_initial_count_answers_as_the_console_does() {
    let payload = console_payload(PROBE)
        .unwrap_or_else(|| panic!("{PROBE}: no capture under the reference profile"));
    assert_eq!(&payload[0..8], &[0; 8], "the probe ran every step");
    let console: Vec<(u32, u32)> = (0..=STEPS.len())
        .map(|i| {
            (
                payload_u32(&payload, 8 + 8 * i),
                payload_u32(&payload, 12 + 8 * i),
            )
        })
        .collect();
    assert_eq!(
        cellgov_records(),
        console,
        "(return code, output word) per step"
    );
}

/// A post to a negative count under the largest maximum is accepted:
/// the room `max - count` there exceeds `i32::MAX`, and the check does
/// not wrap it.
#[test]
fn a_post_to_a_negative_count_under_the_largest_maximum_is_accepted() {
    // (initial, post, value read back); the maximum is i32::MAX.
    let rows: [(i32, i32, u32); 3] = [
        (i32::MIN, i32::MAX, u32::MAX),
        (-1, 1, 0),
        (-1, i32::MAX, (i32::MAX - 1) as u32),
    ];
    for (initial, val, value) in rows {
        let rt = fake_runtime_with_valid_sync_attr(0x10000);
        let mut host = Lv2Host::new();
        let src = UnitId::new(0);
        seed_primary_ppu(&mut host, src);
        let created = host.dispatch(
            Lv2Request::SemaphoreCreate {
                id_ptr: ID_PTR,
                attr_ptr: VALID_SYNC_ATTR_PTR,
                initial,
                max: i32::MAX,
            },
            src,
            &rt,
        );
        let Lv2Dispatch::Immediate { code: 0, effects } = &created else {
            panic!("create({initial}): expected Immediate(0), got {created:?}");
        };
        let id = extract_write_u32(&effects[0]);
        let post = host.dispatch(Lv2Request::SemaphorePost { id, val }, src, &rt);
        assert_eq!(code_of(&post), 0, "post({val}) to initial {initial}");
        let got = host.dispatch(
            Lv2Request::SemaphoreGetValue {
                id,
                out_ptr: VALUE_PTR,
            },
            src,
            &rt,
        );
        let Lv2Dispatch::Immediate { code: 0, effects } = &got else {
            panic!("get_value: expected Immediate(0), got {got:?}");
        };
        assert_eq!(
            extract_write_u32(&effects[0]),
            value,
            "value after post({val}) to initial {initial}"
        );
    }
}

const WAKE_PROBE: &str = "lv2_semaphore_negative_initial_wake";

/// The slots of the wake probe's frame, in payload words.
mod wake_slot {
    pub const FAILED_STEP: usize = 0;
    pub const FAILED_RC: usize = 1;
    pub const CREATE: usize = 2;
    pub const ID_WRITTEN: usize = 3;
    pub const START: usize = 4;
    pub const GV0_RC: usize = 5;
    pub const GV0_VAL: usize = 6;
    pub const FLAG0: usize = 7;
    pub const POST1: usize = 8;
    pub const FLAG1: usize = 9;
    pub const WAIT_RC1: usize = 10;
    pub const GV1_RC: usize = 11;
    pub const GV1_VAL: usize = 12;
    pub const POST2: usize = 13;
    pub const FLAG2: usize = 14;
    pub const WAIT_RC2: usize = 15;
    pub const GV2_RC: usize = 16;
    pub const GV2_VAL: usize = 17;
    pub const EXTRA: usize = 18;
    pub const JOIN: usize = 19;
    pub const WAIT_RC3: usize = 20;
    pub const GV3_RC: usize = 21;
    pub const GV3_VAL: usize = 22;
    pub const DESTROY: usize = 23;
    pub const WORDS: usize = 24;
}

/// The wake probe's slots as CellGov fills them: a second thread parks
/// in a wait on a semaphore created at -1, and two posts of 1 follow.
/// The join slot is left out: a join is the host's, not LV2's, to
/// answer here.
fn cellgov_wake_slots() -> Vec<(usize, u32)> {
    use wake_slot as s;
    let rt = fake_runtime_with_valid_sync_attr(0x10000);
    let mut host = Lv2Host::new();
    let main_unit = UnitId::new(0);
    let waiter_unit = UnitId::new(1);
    seed_primary_ppu(&mut host, main_unit);
    host.ppu_threads_mut()
        .create(
            waiter_unit,
            crate::ppu_thread::PpuThreadAttrs {
                entry: 0,
                arg: 0,
                stack_base: 0,
                stack_size: 0,
                priority: 0,
                tls_base: 0,
            },
        )
        .unwrap();
    let created = host.dispatch(
        Lv2Request::SemaphoreCreate {
            id_ptr: ID_PTR,
            attr_ptr: VALID_SYNC_ATTR_PTR,
            initial: -1,
            max: 4,
        },
        main_unit,
        &rt,
    );
    let Lv2Dispatch::Immediate { code: 0, effects } = &created else {
        panic!("create: expected Immediate(0), got {created:?}");
    };
    let id = extract_write_u32(&effects[0]);
    let mut slots = vec![(s::CREATE, 0), (s::ID_WRITTEN, 1), (s::START, 0)];
    let get_value = |host: &mut Lv2Host| -> (u32, u32) {
        let r = host.dispatch(
            Lv2Request::SemaphoreGetValue {
                id,
                out_ptr: VALUE_PTR,
            },
            main_unit,
            &rt,
        );
        let Lv2Dispatch::Immediate { code: 0, effects } = &r else {
            panic!("get_value: expected Immediate(0), got {r:?}");
        };
        (0, extract_write_u32(&effects[0]))
    };

    // The waiter's wait answer once it runs again: the code the block
    // held. A wait still parked is the probe's PENDING word.
    const PENDING: u32 = 0x5045_4E44;
    let parked = host.dispatch(
        Lv2Request::SemaphoreWait {
            id,
            timeout: 2_000_000,
        },
        waiter_unit,
        &rt,
    );
    let Lv2Dispatch::Block {
        pending: PendingResponse::ReturnCode { code: wake_code },
        ..
    } = parked
    else {
        panic!("wait at count -1: expected Block, got {parked:?}");
    };
    let wake_code = wake_code as u32;

    let (rc, val) = get_value(&mut host);
    slots.extend([(s::GV0_RC, rc), (s::GV0_VAL, val), (s::FLAG0, 0)]);

    let mut returned = false;
    let post = |host: &mut Lv2Host, returned: &mut bool| -> (u32, u32, u32) {
        let r = host.dispatch(Lv2Request::SemaphorePost { id, val: 1 }, main_unit, &rt);
        let code = match &r {
            Lv2Dispatch::Immediate { code, .. } => *code as u32,
            Lv2Dispatch::WakeAndReturn {
                code,
                woken_unit_ids,
                ..
            } => {
                assert_eq!(woken_unit_ids, &vec![waiter_unit]);
                *returned = true;
                *code as u32
            }
            other => panic!("post: expected Immediate or WakeAndReturn, got {other:?}"),
        };
        let wait_rc = if *returned { wake_code } else { PENDING };
        (code, u32::from(*returned), wait_rc)
    };

    let (code, flag, wait_rc) = post(&mut host, &mut returned);
    let (rc, val) = get_value(&mut host);
    slots.extend([
        (s::POST1, code),
        (s::FLAG1, flag),
        (s::WAIT_RC1, wait_rc),
        (s::GV1_RC, rc),
        (s::GV1_VAL, val),
    ]);

    let (code, flag, wait_rc) = post(&mut host, &mut returned);
    let (rc, val) = get_value(&mut host);
    slots.extend([
        (s::POST2, code),
        (s::FLAG2, flag),
        (s::WAIT_RC2, wait_rc),
        (s::GV2_RC, rc),
        (s::GV2_VAL, val),
    ]);

    // No release post is needed once the waiter has returned.
    slots.push((s::EXTRA, 0));
    slots.push((s::WAIT_RC3, if returned { wake_code } else { PENDING }));
    let (rc, val) = get_value(&mut host);
    slots.extend([(s::GV3_RC, rc), (s::GV3_VAL, val)]);
    let destroyed = host.dispatch(Lv2Request::SemaphoreDestroy { id }, main_unit, &rt);
    slots.push((s::DESTROY, code_of(&destroyed)));
    slots
}

#[test]
fn a_post_wakes_a_waiter_parked_on_a_negative_count_as_the_console_does() {
    let payload = console_payload(WAKE_PROBE)
        .unwrap_or_else(|| panic!("{WAKE_PROBE}: no capture under the reference profile"));
    assert_eq!(payload.len(), 4 * wake_slot::WORDS, "frame size");
    let console = |slot: usize| payload_u32(&payload, 4 * slot);
    assert_eq!(
        console(wake_slot::FAILED_STEP),
        0,
        "the probe ran every step"
    );
    assert_eq!(console(wake_slot::FAILED_RC), 0);
    assert_eq!(console(wake_slot::JOIN), 0, "the waiter joined");
    for (slot, value) in cellgov_wake_slots() {
        assert_eq!(value, console(slot), "slot {slot} (payload word)");
    }
}

/// A create answers `CELL_EINVAL` for a maximum of 0 or below and for an
/// initial count above the maximum, and accepts an initial count up to
/// the maximum, a negative one included. The first two refusals and the
/// acceptance of a negative count under a positive maximum are the
/// capture of `lv2_semaphore_refusals_wakes`; `initial == max` is the
/// edge of its refusal of `initial > max`.
#[test]
fn a_semaphore_create_refuses_a_zero_maximum_and_an_initial_above_it() {
    // (initial, max, accepted), sorted by initial.
    for (initial, max, accepted) in [
        (-2, -1, false),
        (-1, 0, false),
        (-1, 4, true),
        (0, 0, false),
        (1, 1, true),
        (2, 1, false),
    ] {
        let rt = fake_runtime_with_valid_sync_attr(0x10000);
        let mut host = Lv2Host::new();
        let src = UnitId::new(0);
        seed_primary_ppu(&mut host, src);
        let created = host.dispatch(
            Lv2Request::SemaphoreCreate {
                id_ptr: ID_PTR,
                attr_ptr: VALID_SYNC_ATTR_PTR,
                initial,
                max,
            },
            src,
            &rt,
        );
        let expected = if accepted { 0 } else { errno::CELL_EINVAL.code };
        let got = match &created {
            Lv2Dispatch::Immediate { code, .. } => *code as u32,
            other => panic!("create({initial}, {max}): expected Immediate, got {other:?}"),
        };
        assert_eq!(got, expected, "create({initial}, {max})");
    }
}

/// A post to a semaphore at -1 under a maximum of 4 is accepted up to
/// the maximum, where the count reaches 4, and answers `CELL_EBUSY` past
/// it, which leaves the count at -1.
#[test]
fn a_post_to_a_negative_count_stops_at_the_maximum() {
    // (post, answer, value read back), sorted by post.
    for (val, answer, value) in [(5, 0, 4), (6, errno::CELL_EBUSY.code, u32::MAX)] {
        let rt = fake_runtime_with_valid_sync_attr(0x10000);
        let mut host = Lv2Host::new();
        let src = UnitId::new(0);
        seed_primary_ppu(&mut host, src);
        let created = host.dispatch(
            Lv2Request::SemaphoreCreate {
                id_ptr: ID_PTR,
                attr_ptr: VALID_SYNC_ATTR_PTR,
                initial: -1,
                max: 4,
            },
            src,
            &rt,
        );
        let Lv2Dispatch::Immediate { code: 0, effects } = &created else {
            panic!("create: expected Immediate(0), got {created:?}");
        };
        let id = extract_write_u32(&effects[0]);
        let post = host.dispatch(Lv2Request::SemaphorePost { id, val }, src, &rt);
        assert_eq!(code_of(&post), answer, "post({val})");
        let got = host.dispatch(
            Lv2Request::SemaphoreGetValue {
                id,
                out_ptr: VALUE_PTR,
            },
            src,
            &rt,
        );
        let Lv2Dispatch::Immediate { code: 0, effects } = &got else {
            panic!("get_value: expected Immediate(0), got {got:?}");
        };
        assert_eq!(
            extract_write_u32(&effects[0]),
            value,
            "value after post({val})"
        );
    }
}
