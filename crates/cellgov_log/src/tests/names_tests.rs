use cellgov_diag::event;

use super::*;
use crate::message;

#[test]
fn a_number_shows_with_the_name_of_its_own_kind() {
    let rows: [(&dyn fmt::Display, &str); 15] = [
        (&CellError(0), "CELL_OK (0x0)"),
        (&CellError(22), "0x16"),
        (&CellError(0x8001_0005), "CELL_ESRCH (0x80010005)"),
        (
            &CellError(0x8001_051D),
            "SS_ACCESS_CONTROL_UNKNOWN_PKG_ID (0x8001051d)",
        ),
        (&CellError(0x8001_1001), "CELL_PRX_ERROR_ERROR (0x80011001)"),
        (
            &CellError(0x8011_1006),
            "SYS_USBD_ERROR_PRODUCT_NOT_REGISTERED (0x80111006)",
        ),
        (&CellError(u32::MAX), "0xffffffff"),
        (&SystemCall(22), "sys_process_exit (22)"),
        // No source names call 462.
        (&SystemCall(462), "UNS_FUNC_462 (462)"),
        (&SystemCall(0x8001_0005), "2147549189"),
        (&SystemCall(u64::MAX), "18446744073709551615"),
        (&Hypercall(31), "did_update_interrupt_mask (31)"),
        (&Hypercall(137), "disable_spe_execution_locked (137)"),
        // The low 16 bits are 31.
        (&Hypercall(0x1_001F), "65567"),
        (&Hypercall(u64::MAX), "18446744073709551615"),
    ];
    for (number, text) in rows {
        assert_eq!(number.to_string(), text);
    }
}

#[test]
fn a_field_of_an_event_shows_the_name() {
    let event = event!(
        "test",
        "{call}: {code}",
        call = SystemCall(22),
        code = CellError(1)
    );
    assert_eq!(message(&event), "sys_process_exit (22): 0x1");
}

#[test]
fn r3_gives_a_code_only_if_it_is_sign_extended() {
    let rows = [
        (0, Some(0)),
        (0xFFFF_FFFF_8001_0005, Some(0x8001_0005)),
        (0x8001_0005, None),
        (0x1_0000_0000, None),
    ];
    for (r3, code) in rows {
        assert_eq!(CellError::of_r3(r3), code.map(CellError), "{r3:#x}");
    }
}
