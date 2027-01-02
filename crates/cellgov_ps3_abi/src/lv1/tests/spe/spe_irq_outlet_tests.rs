use super::tests::captured;
use super::*;

#[test]
fn the_kernels_boot_spe_has_the_captured_outlet_ids() {
    let call = game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot call");
    assert_eq!(
        call.outlets,
        [
            captured("outlet_0"),
            captured("outlet_1"),
            captured("outlet_2")
        ]
    );
}

#[test]
fn each_spes_outlet_ids_rise_in_class_order_above_its_spe_id() {
    // Facts: `lv1.spe.id_of_a_new_spe.3`, `lv1.spe.irq_outlets_of_a_type_1_spe.1`, `lv1.interrupt.port_id.3`.
    let calls: Vec<&GameOsSpeCall> = GAME_OS_SPE_CALLS
        .iter()
        .flat_map(|calls| calls.calls)
        .collect();
    assert!(!calls.is_empty());
    for call in calls {
        let mut previous = call.id;
        for outlet in call.outlets {
            assert!(outlet > previous, "0x{:016x}: {:?}", call.sc, call.outlets);
            previous = outlet;
        }
    }
}

#[test]
fn the_boot_call_is_found_by_its_spe_id_alone() {
    let call = game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot call");
    assert_eq!(game_os_spe_by_id("4.93", call.id), Some(call));
    assert_eq!(game_os_spe_by_id("4.93", call.id + 1), None);
    assert_eq!(game_os_spe_by_id("4.92", call.id), None);
}

#[test]
fn a_call_in_a_firmwares_second_row_is_found_by_its_spe_id() {
    const FIRST: GameOsSpeCall = GAME_OS_SPE_CALLS[0].calls[0];
    const SECOND: GameOsSpeCall = GameOsSpeCall { id: 99, ..FIRST };
    const TABLE: &[GameOsSpeCalls] = &[
        GameOsSpeCalls {
            firmware: "4.93",
            calls: &[FIRST],
        },
        GameOsSpeCalls {
            firmware: "4.93",
            calls: &[SECOND],
        },
    ];
    assert_eq!(by_id_in(TABLE, "4.93", 99), Some(&SECOND));
    assert_eq!(by_id_in(TABLE, "4.93", FIRST.id), Some(&FIRST));
}
