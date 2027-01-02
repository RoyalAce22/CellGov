use super::*;

#[test]
fn a_take_with_a_negative_decrementer_enters_the_vector_and_dec_counts_down_from_0() {
    // The PPE ranks the mediated external interrupt above the decrementer interrupt
    // [CBE-Handbook p:291 s:9.10].
    // The lv1 handler finds the decrementer negative [OFW-4.93 lv1 a:0x2C632C-0x2C6334] and
    // writes DEC = 0 [OFW-4.93 lv1 a:0x1B88-0x1BA0]. The handler at the vector then sets EE, and
    // the decrementer interrupt comes when DEC goes below 0.
    let (kernel, _) = requesting_kernel(After::NegativeDecrementer);
    let run = run_kernel_from_entry(&kernel, FW_MEDIATED, 2_000).unwrap();
    assert_eq!(fault_pc(&run), DEC_FROM_0);
    let thread0 = run.thread0.expect("thread 0's position");
    let entered = |vector| thread0.recent_pcs.iter().position(|&pc| pc == vector);
    let external = entered(EXTERNAL_INTERRUPT_VECTOR).expect("the external vector");
    let decrementer = entered(VECTOR_DECREMENTER).expect("the decrementer vector");
    assert!(
        external < decrementer,
        "recent pcs {:x?}",
        thread0.recent_pcs
    );
}
