use super::*;
use crate::message;

#[test]
fn a_gap_has_its_case_and_its_need_in_each_line() {
    const PLAIN: Gap = Gap::not_modelled(System::Lv1, "a call");
    const FULL: Gap = PLAIN.when("a bit is 0").needs("a layout");
    let rows = [
        (PLAIN, "lv1: Not modelled: a call"),
        (
            PLAIN.when("a bit is 0"),
            "lv1: Not modelled: a call, when a bit is 0",
        ),
        (
            PLAIN.needs("a layout"),
            "lv1: Not modelled: a call (needs: a layout)",
        ),
        (
            FULL,
            "lv1: Not modelled: a call, when a bit is 0 (needs: a layout)",
        ),
        (
            Gap::not_provided(System::Storage, "an image"),
            "storage: Not provided: an image",
        ),
    ];
    for (gap, line) in rows {
        assert_eq!(gap_line(&gap), line);
        assert_eq!(message(&gap.event("test")), line);
    }
    assert_eq!(
        stop_line(&StopReason::Gap(FULL)),
        "lv1: Stopped: not modelled: a call, when a bit is 0 (needs: a layout)"
    );
    let fault = StopReason::Event(System::Ppu, "a fault".to_string());
    assert_eq!(stop_line(&fault), "ppu: Stopped: a fault");
}
