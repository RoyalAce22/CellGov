use super::*;

#[test]
fn the_dispatcher_accepts_exactly_the_ids_of_its_mask() {
    // [OFW-4.93 lv1 a:0x272C84-0x272CA8] The dispatcher builds the mask `0x0001_02D2_1E1B_0006`.
    // [OFW-4.93 lv1 a:0x272C7C] The dispatcher refuses an ID above `0x30`.
    let accepted: Vec<u32> = (0..=0xFF).filter(|&id| command_accepted(id)).collect();
    assert_eq!(
        accepted,
        vec![1, 2, 16, 17, 19, 20, 25, 26, 27, 28, 33, 36, 38, 39, 41, 48]
    );
    assert!(accepted.contains(&CONTROLLER_QUERY_COMMAND));
    assert!(!command_accepted(u32::MAX));
}
