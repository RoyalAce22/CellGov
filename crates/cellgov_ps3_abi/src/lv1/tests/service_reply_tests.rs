use super::{output_source, OutputSource, SERVICE_REPLIES};
use crate::lv1::status::zero_extended;
use crate::lv1::table::runs_service;

#[test]
fn each_reply_row_ascends_and_names_a_number_that_runs_the_service_thunk() {
    assert_eq!(SERVICE_REPLIES.len(), 11);
    for pair in SERVICE_REPLIES.windows(2) {
        assert!(pair[0].number < pair[1].number, "{pair:?}");
    }
    for row in SERVICE_REPLIES {
        assert_eq!(
            runs_service("4.93", row.number, false),
            Some(true),
            "{row:?}"
        );
    }
}

#[test]
fn the_source_of_the_outputs_follows_the_reply_words_that_the_service_writes() {
    use OutputSource::{Every, Service, Unknown};
    let failed = zero_extended(-6);
    let rows = [
        // No console capture gives the table of 3.70.
        ("3.70", 0, false, 0, Unknown),
        // The allocation function stores both words only when it returns 0
        // [OFW-4.93 lv1 a:0x2DF280-0x2DF290].
        ("4.93", 0, false, 0, Service(2)),
        ("4.93", 0, false, failed, Service(0)),
        // The Invalid HV Call function writes r3 alone
        // [OFW-4.93 lv1 a:0x2C8B80-0x2C8B8C].
        ("4.93", 14, false, zero_extended(-20), Every),
        // [OFW-4.93 lv1 a:0x2D8328-0x2D836C]
        ("4.93", 15, false, 0, Service(0)),
        ("4.93", 15, false, failed, Service(0)),
        // The direct handler of 74 [OFW-4.93 lv1 a:0x2EBDA8-0x2EBDC4].
        ("4.93", 74, false, 0, Every),
        // The worker stores both words for each status
        // [OFW-4.93 lv1 a:0x2E53A4-0x2E53B8] [OFW-4.93 lv1 a:0x2E54BC-0x2E54EC].
        ("4.93", 91, false, 0, Service(2)),
        ("4.93", 91, false, failed, Service(2)),
        // The vector refuses a problem-state call before the thunk runs.
        ("4.93", 91, true, failed, Every),
        // CellGov answers no 92, and SERVICE_REPLIES has no row for it.
        ("4.93", 92, false, 0, Unknown),
        // [OFW-4.93 lv1 a:0x312800-0x312814]
        ("4.93", 105, false, 0, Service(0)),
        // [OFW-4.93 lv1 a:0x313070-0x31307C]
        ("4.93", 106, false, 0, Service(0)),
        // [OFW-4.93 lv1 a:0x312FA8-0x312FB4]
        ("4.93", 107, false, 0, Service(1)),
        // [OFW-4.93 lv1 a:0x313314-0x313320]
        ("4.93", 109, false, 0, Service(0)),
        // [OFW-4.93 lv1 a:0x2DA0F8-0x2DA108]
        ("4.93", 116, false, 0, Service(1)),
        ("4.93", 116, false, failed, Service(0)),
        // [OFW-4.93 lv1 a:0x2D8FF4-0x2D9030]
        ("4.93", 117, false, 0, Service(0)),
        ("4.93", 117, false, failed, Service(0)),
        // [OFW-4.93 lv1 a:0x2DDE34-0x2DDE40] [OFW-4.93 lv1 a:0x2DDC90-0x2DDCA0]
        ("4.93", 122, false, 0, Service(1)),
        ("4.93", 122, false, failed, Service(0)),
        // [OFW-4.93 lv1 a:0x313258-0x313264]
        ("4.93", 231, false, 0, Service(0)),
        // The table has 256 entries.
        ("4.93", 256, false, zero_extended(-20), Unknown),
    ];
    for (firmware, number, problem_state, r3, source) in rows {
        assert_eq!(
            output_source(firmware, number, problem_state, r3),
            source,
            "{firmware} {number} problem state {problem_state} r3 {r3:#x}"
        );
    }
}
