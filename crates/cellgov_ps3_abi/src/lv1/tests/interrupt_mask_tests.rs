use super::*;
use crate::lv1::status::{zero_extended, LV1_NO_ENTRY};

#[test]
fn each_refusal_marks_the_argument_it_names() {
    let marked = |register: u32, status: i64| (1u64 << (32 + register - 3)) | zero_extended(status);
    assert_eq!(INTERRUPT_MASK_PPE_ID_R3, marked(3, LV1_NO_ENTRY));
    assert_eq!(INTERRUPT_MASK_THREAD_R3, marked(4, LV1_NO_ENTRY));
}
