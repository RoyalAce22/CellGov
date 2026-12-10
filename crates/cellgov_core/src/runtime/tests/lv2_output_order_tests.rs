//! LV2 output writes into a read-only page: a call whose kernel writes
//! its outputs in order, and a call that keeps the all-or-none rule.

use cellgov_lv2::Lv2Request;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv2::errno::CELL_EFAULT;

use super::*;

/// Two writable words.
const RW_A: u32 = 0x1000;
const RW_B: u32 = 0x1010;
/// A word in the read-only page.
const RO: u32 = 0x1_0000;
/// An address that no region holds.
const UNMAPPED: u32 = 0x8_0000;
/// The value of each word before the call.
const FILL: u64 = 0xEEEE_EEEE_EEEE_EEEE;

/// A runtime whose memory refuses writes to the page at `RO`, and the
/// unit that makes the call.
fn build_protected() -> (Runtime, UnitId) {
    let mut mem = GuestMemory::new(0x2_0000);
    for at in [RW_A, RW_B, RO] {
        let range = ByteRange::new(GuestAddr::new(u64::from(at)), 8).expect("range");
        mem.apply_commit(range, &FILL.to_be_bytes())
            .expect("the fill lands");
    }
    mem.declare_read_only(u64::from(RO), 0x1_0000);
    mem.protect_read_only();
    let mut rt = Runtime::new(mem, Budget::new(1), 100);
    let source = rt
        .registry_mut()
        .register_with(|id| CountingUnit::new(id, 1));
    (rt, source)
}

/// A case: its name, the request, the return code, each word with its
/// value after the call, and the count of logged invariant breaks.
type Case = (&'static str, Lv2Request, u64, &'static [(u32, u64)], usize);

fn read_u64(rt: &Runtime, at: u32) -> u64 {
    let range = ByteRange::new(GuestAddr::new(u64::from(at)), 8).expect("range");
    let bytes = rt.memory().read(range).expect("backed");
    u64::from_be_bytes(bytes[..].try_into().expect("8 bytes"))
}

#[test]
fn a_read_only_output_ends_only_an_in_order_call_with_efault_after_the_writes_in_front() {
    let efault: u64 = CELL_EFAULT.into();
    let time = |sec_ptr, nsec_ptr| Lv2Request::TimeGetCurrentTime { sec_ptr, nsec_ptr };
    // The time of the call is zero, so a written word reads 0.
    let cases: [Case; 5] = [
        (
            "time into writable words",
            time(RW_A, RW_B),
            0,
            &[(RW_A, 0), (RW_B, 0)],
            0,
        ),
        (
            "time with read-only nanoseconds",
            time(RW_A, RO),
            efault,
            &[(RW_A, 0), (RO, FILL)],
            0,
        ),
        (
            "time with read-only seconds",
            time(RO, RW_B),
            efault,
            &[(RO, FILL), (RW_B, FILL)],
            0,
        ),
        (
            "time with unmapped seconds",
            time(UNMAPPED, RO),
            0,
            &[(RO, FILL)],
            1,
        ),
        (
            "timezone with read-only summer time",
            Lv2Request::TimeGetTimezone {
                timezone_ptr: RW_A,
                summer_time_ptr: RO,
            },
            0,
            &[(RW_A, FILL), (RO, FILL)],
            1,
        ),
    ];
    for (case, request, code, words, breaks) in cases {
        let (mut rt, source) = build_protected();
        rt.dispatch_lv2_request(request, source);
        assert_eq!(
            rt.registry_mut().drain_syscall_return(source),
            Some(code),
            "{case}"
        );
        for &(at, value) in words {
            assert_eq!(read_u64(&rt, at), value, "{case}: the word at {at:#x}");
        }
        assert_eq!(
            rt.lv2_host().observability().invariant_break_count,
            breaks,
            "{case}"
        );
    }
}
