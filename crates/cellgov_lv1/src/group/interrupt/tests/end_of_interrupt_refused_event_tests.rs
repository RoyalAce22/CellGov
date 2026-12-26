//! An end of interrupt whose node list gives an event that the model does
//! not cover.

use super::*;

#[test]
fn an_end_of_interrupt_is_the_refusal_of_the_event_that_its_node_list_gives() {
    let state = interrupt(UART_OUTLET, true, true, PLUG_BIT);
    let mut r = eoi(PPE, 1, 9);
    r.thread = None;
    // The clear alone does not read the caller's hardware thread.
    assert_eq!(
        end(&r, "4.93", &state, &uart(0)),
        HypercallDisposition::Answered(cleared(UART_OUTLET, 0))
    );
    assert_eq!(
        end(&r, "4.93", &state, &uart(1)),
        refused(
            &r,
            "an event on a plug of a running thread, from a unit that names no hardware thread"
        )
    );
}
