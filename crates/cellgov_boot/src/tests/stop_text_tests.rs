//! The name of the call in the text of each stop that a hypercall made.

use cellgov_diag::{Gap, System};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::repository::RepositoryKey;

use super::*;

const UNIT: UnitId = UnitId::new(1);
const PC: u64 = 0x40;

#[test]
fn the_text_of_a_refusal_starts_with_the_name_and_the_number_of_its_call() {
    let what = Gap::not_modelled(System::Lv1, "a case");
    let at = "UnitId(1) at pc 0x0000000000000040";
    let key = RepositoryKey {
        lpar: 1,
        n1: u64::from(u32::from_be_bytes(*b"bi\0\0")),
        n2: u64::from_be_bytes(*b"rgntotal"),
        n3: 0,
        n4: 0,
    };
    let cases = [
        (
            HypercallRefusal::Unmodelled {
                number: 74,
                unit: UNIT,
                pc: PC,
            },
            format!("get_logical_partition_id (74) from {at}"),
        ),
        (
            HypercallRefusal::Unmodelled {
                number: 1024,
                unit: UNIT,
                pc: PC,
            },
            format!("hypercall 1024 from {at}"),
        ),
        (
            HypercallRefusal::ProblemState {
                number: 74,
                unit: UNIT,
                pc: PC,
            },
            format!("get_logical_partition_id (74) from problem state of {at}"),
        ),
        (
            HypercallRefusal::UnmodelledInput {
                number: 245,
                unit: UNIT,
                pc: PC,
                what,
            },
            format!("storage_read (245) from {at}: a case"),
        ),
        (
            HypercallRefusal::RepositorySecondValueUnobserved {
                key,
                unit: UNIT,
                pc: PC,
                lr: 0x80,
            },
            format!(
                "read_repository_node (91) from {at}, lr 0x0000000000000080: the second value of \
                 repository node lpar 1 bi.rgntotal"
            ),
        ),
        (
            HypercallRefusal::SystemManagerRequest {
                unit: UNIT,
                pc: PC,
                service: 9,
            },
            format!(
                "write_virtual_uart (163) from {at}: the system manager's reply to a request of \
                 service id 0x0009"
            ),
        ),
        (
            HypercallRefusal::MediatedExternal {
                unit: UNIT,
                pc: PC,
                what,
            },
            format!(
                "the mediated external interrupt that UnitId(1) took at pc 0x{PC:016x}: a case"
            ),
        ),
    ];
    for (refusal, text) in cases {
        assert_eq!(refusal_text(&refusal), text);
    }
}

#[test]
fn the_text_of_an_mfc_stop_names_the_call_that_left_the_bytes() {
    let origin = UnsourcedOrigin {
        hypercall: 67,
        what: "a copy of MFC_DAR",
    };
    let cases = [
        (
            SpuMfcStop::UnsourcedMainStorage { real: 0x10, origin },
            "the MFC of physical SPU 3: a queued command reads the unknown value at real \
             0x0000000000000010: get_spe_interrupt_status (67) left a copy of MFC_DAR",
        ),
        (
            SpuMfcStop::TakenBack,
            "the MFC of physical SPU 3: lv1 took the SPU back while the MFC held a command",
        ),
    ];
    for (stop, text) in cases {
        assert_eq!(spu_mfc_text(&RefusedSpuMfc { spu: 3, stop }), text);
    }
}
