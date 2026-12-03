use super::*;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::repository::{
    field, first_field, BOOT_RECORD_4_93, BOOT_RECORD_CAPTURE, READ_WRAPPER_SC_4_93,
};
use cellgov_time::GuestTicks;

/// The reads of the capture's frame: three locator words and the 24
/// words of the boot repository record.
const BOOT_RECORD_READS: usize = 27;

/// The `bi.rgntotal` value that the capture [`BOOT_RECORD_CAPTURE`] read
/// at +0x68 of the 4.93 kernel's boot repository record. The README of
/// the capture gives the offset. The value is `None` when the probe has no
/// capture under the reference profile.
fn captured_rgntotal() -> Option<u64> {
    let path = cellgov_micro_suite::reference_capture!(BOOT_RECORD_CAPTURE, "cgov_frame.bin")?;
    let frame = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(&frame[0..4], b"CGOV", "frame magic");
    let len = u32::from_be_bytes(frame[4..8].try_into().expect("4 bytes")) as usize;
    assert_eq!(frame.len(), 8 + len, "one whole frame");
    assert_eq!(len, BOOT_RECORD_READS * 16, "{BOOT_RECORD_READS} reads");
    let word = |b: &[u8]| u64::from_be_bytes(b.try_into().expect("8 bytes"));
    let hits: Vec<u64> = frame[8..]
        .chunks_exact(16)
        .filter(|pair| word(&pair[..8]) == BOOT_RECORD_4_93 + 0x68)
        .map(|pair| word(&pair[8..]))
        .collect();
    assert_eq!(hits.len(), 1, "{}: one read of bi.rgntotal", path.display());
    Some(hits[0])
}

/// The return address of the 4.93 kernel's `bi.rgntotal` accessor
/// [OFW-4.93 lv2_kernel a:0x800000000000c94c].
const RGNTOTAL_READER: u64 = 0x8000_0000_0000_c94c;

/// The return address of the 4.93 kernel's `be.0.clock` accessor
/// [OFW-4.93 lv2_kernel a:0x800000000000c85c].
const BE_CLOCK_READER: u64 = 0x8000_0000_0000_c85c;

fn rgntotal_read_from(pc: u64, lr: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(0),
        number: 91,
        inputs: [
            2,
            first_field(b"bi", 0),
            field(b"rgntotal", 0),
            0,
            0,
            0,
            0,
            0,
        ],
        pc,
        lr,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::ZERO,
    }
}

fn unobserved_refusal(r: &HypercallRequest) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::RepositorySecondValueUnobserved {
        key: key_of(r),
        unit: r.unit,
        pc: r.pc,
        lr: r.lr,
    })
}

#[test]
fn a_read_from_the_site_that_discards_the_unobserved_second_value_answers_the_first() {
    let Some(rgntotal) = captured_rgntotal() else {
        return;
    };
    let r = rgntotal_read_from(READ_WRAPPER_SC_4_93, RGNTOTAL_READER);
    assert_eq!(
        read_node(&r, Some("4.93")),
        HypercallDisposition::Answered(HypercallAnswer::success([rgntotal, 0]))
    );
}

#[test]
fn a_read_of_an_unobserved_second_value_from_another_caller_is_a_refusal_naming_the_key() {
    let r = rgntotal_read_from(READ_WRAPPER_SC_4_93, BE_CLOCK_READER);
    assert_eq!(read_node(&r, Some("4.93")), unobserved_refusal(&r));
}

#[test]
fn a_read_of_an_unobserved_second_value_from_another_sc_is_a_refusal_naming_the_key() {
    let r = rgntotal_read_from(0x8000_0000_0000_d000, RGNTOTAL_READER);
    assert_eq!(read_node(&r, Some("4.93")), unobserved_refusal(&r));
}
