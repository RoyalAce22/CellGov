use super::*;

#[test]
fn the_4_93_handler_has_a_worker_for_each_type_from_0_to_2() {
    let workers: Vec<(u64, u32)> = (0..=2)
        .filter_map(|spe_type| construct_logical_spe_worker("4.93", spe_type))
        .map(|worker| (worker.spe_type, worker.worker))
        .collect();
    assert_eq!(workers, [(0, 0x2FB734), (1, 0x31588C), (2, 0x3186CC)]);
}

#[test]
fn a_type_above_2_or_an_unread_firmware_has_no_worker() {
    assert_eq!(construct_logical_spe_worker("4.93", 3), None);
    assert_eq!(construct_logical_spe_worker("4.93", u64::MAX), None);
    assert_eq!(
        construct_logical_spe_worker("4.92", LOGICAL_SPE_TYPE_1),
        None
    );
}

#[test]
fn each_firmware_with_a_worker_has_a_read_handler() {
    assert!(!CONSTRUCT_LOGICAL_SPE_WORKERS.is_empty());
    for worker in CONSTRUCT_LOGICAL_SPE_WORKERS {
        assert!(
            construct_logical_spe_handler(worker.firmware).is_some(),
            "{}",
            worker.firmware
        );
    }
}

#[test]
fn a_type_0_spe_holds_the_state_that_enable_requires_and_a_type_1_spe_does_not() {
    assert_eq!(LOGICAL_SPE_TYPE_0_STATE, 0x0001_0000_0000_0000);
    assert_eq!(LOGICAL_SPE_TYPE_0_STATE, ENABLE_LOGICAL_SPE_STATE);
    assert_ne!(LOGICAL_SPE_TYPE_1_STATE, ENABLE_LOGICAL_SPE_STATE);
}
