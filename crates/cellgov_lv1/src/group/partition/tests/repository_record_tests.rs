use super::*;
use crate::answer::unmodelled;
use crate::group::storage::StorageChange;
use cellgov_ps3_abi::lv1::repository::{field, first_field, READ_WRAPPER_SC_4_93};
use cellgov_ps3_abi::lv1::storage_registration::registration;
use cellgov_time::GuestTicks;

/// The return address of the 4.93 kernel's `bi.rgntotal` accessor
/// [OFW-4.93 lv2_kernel a:0x800000000000c94c].
const RGNTOTAL_READER: u64 = 0x8000_0000_0000_c94c;

/// The return address of the 4.93 kernel's `be.0.clock` accessor
/// [OFW-4.93 lv2_kernel a:0x800000000000c85c].
const BE_CLOCK_READER: u64 = 0x8000_0000_0000_c85c;

fn request(inputs: [u64; 5], lr: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(0),
        number: 91,
        inputs: [
            inputs[0], inputs[1], inputs[2], inputs[3], inputs[4], 0, 0, 0,
        ],
        pc: READ_WRAPPER_SC_4_93,
        lr,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    }
}

fn rgntotal(lr: u64) -> HypercallRequest {
    request([2, first_field(b"bi", 0), field(b"rgntotal", 0), 0, 0], lr)
}

/// lpar 1's `bus+<bus>.<n2>.<n3>`.
fn bus(bus: u64, n2: u64, n3: u64) -> HypercallRequest {
    request(
        [1, first_field(b"bus", bus), n2, n3, 0],
        0x8000_0000_0000_1234,
    )
}

fn registered(device: u64) -> StorageState {
    let mut state = StorageState::default();
    state.apply(StorageChange::DeviceRegistered(device));
    state
}

#[test]
fn the_record_names_the_read_site_and_the_basis_of_the_answer_or_refusal() {
    let dev_3_port = bus(4, field(b"dev", 3), field(b"port", 0));
    let cases = [
        (
            "absent",
            bus(1, field(b"dev", 1), field(b"intr", 2)),
            StorageState::default(),
            ReadBasis::Absent,
        ),
        (
            "node",
            bus(4, field(b"type", 0), 0),
            StorageState::default(),
            ReadBasis::Node,
        ),
        (
            "placeholder",
            dev_3_port,
            registered(4),
            ReadBasis::Registration,
        ),
        (
            "registration",
            dev_3_port,
            registered(3),
            ReadBasis::Registration,
        ),
        (
            "site",
            rgntotal(RGNTOTAL_READER),
            StorageState::default(),
            ReadBasis::Site,
        ),
        (
            "unlisted_site",
            rgntotal(BE_CLOCK_READER),
            StorageState::default(),
            ReadBasis::UnlistedSite,
        ),
        (
            "unsourced",
            dev_3_port,
            StorageState::default(),
            ReadBasis::Unsourced,
        ),
    ];
    for (name, r, storage, basis) in cases {
        let disposition = read_node_after_registrations(&r, Some("4.93"), &storage);
        assert_eq!(
            matches!(disposition, HypercallDisposition::Answered(_)),
            basis.answered(),
            "{name}"
        );
        let record = read_record(&r, Some("4.93"), &storage, &disposition);
        assert_eq!(record.basis, basis, "{name}");
        assert_eq!((record.pc, record.lr), (r.pc, r.lr), "{name}");
        assert_eq!(record.values.is_some(), basis.answered(), "{name}");
        let refused_return = HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
            number: r.number,
            unit: r.unit,
            pc: r.pc,
            what: unmodelled("a refused return"),
        });
        let returned = read_record(&r, Some("4.93"), &storage, &refused_return);
        let expected = if basis.answered() {
            ReadBasis::ReturnRefused
        } else {
            basis
        };
        assert_eq!(returned.basis, expected, "{name} with a refused return");
        assert_eq!(returned.values, None, "{name} with a refused return");
    }
}

#[test]
fn a_read_basis_is_an_answer_unless_it_is_a_refusal() {
    let cases = [
        (ReadBasis::Absent, true),
        (ReadBasis::Node, true),
        (ReadBasis::Registration, true),
        (ReadBasis::ReturnRefused, false),
        (ReadBasis::Site, true),
        (ReadBasis::UnlistedSite, false),
        (ReadBasis::Unsourced, false),
    ];
    assert_eq!(cases.len(), 7);
    for (basis, answered) in cases {
        assert_eq!(basis.answered(), answered, "{basis:?}");
    }
}

#[test]
fn the_record_holds_the_devices_registered_at_the_read() {
    // The initializer's placeholder of port is (0, 0xDEADBEEF)
    // [OFW-4.93 lv1 a:0x252130-0x25238C].
    let dev_3_port = bus(4, field(b"dev", 3), field(b"port", 0));
    // The registration table uses device 3's port from the post-boot console capture.
    let device_3_port = registration("4.93")
        .and_then(|source| source.device(3))
        .expect("device 3 of the 4.93 table")
        .port;
    let mut both = registered(4);
    both.apply(StorageChange::DeviceRegistered(0));
    let cases = [
        ("before", StorageState::default(), 0, None),
        ("device 4", registered(4), 0x10, Some((0, 0xDEAD_BEEF))),
        ("devices 0 and 4", both, 0x11, Some((0, 0xDEAD_BEEF))),
        ("device 3", registered(3), 0x8, Some((device_3_port, 0))),
    ];
    for (name, storage, mask, values) in cases {
        let disposition = read_node_after_registrations(&dev_3_port, Some("4.93"), &storage);
        let record = read_record(&dev_3_port, Some("4.93"), &storage, &disposition);
        assert_eq!((record.registered, record.values), (mask, values), "{name}");
    }
}
