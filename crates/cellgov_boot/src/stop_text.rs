//! The text of a stop that a hypercall made, with the name of the call.

use cellgov_core::{CallNumber, RefusedSpuMfc, SpuMfcStop};
use cellgov_log::about_call;
use cellgov_lv1::HypercallRefusal;
use cellgov_mem::UnsourcedOrigin;

/// Where `refusal` stopped the run: its call or its interrupt.
pub fn refusal_place_text(refusal: &HypercallRefusal) -> String {
    let call = refusal.number().map(CallNumber::Hypercall);
    about_call(call, &refusal.place())
}

/// Where `refusal` stopped the run, and the values of its case.
pub fn refusal_text(refusal: &HypercallRefusal) -> String {
    let place = refusal_place_text(refusal);
    match refusal.case() {
        Some(case) => format!("{place}: {case}"),
        None => place,
    }
}

/// The call that left a byte with no known value, and what it left.
pub fn unsourced_text(origin: &UnsourcedOrigin) -> String {
    let call = CallNumber::Hypercall(origin.hypercall);
    about_call(Some(call), &format!("left {}", origin.what))
}

/// The stop at the MFC of a physical SPU.
pub fn spu_mfc_text(refused: &RefusedSpuMfc) -> String {
    match &refused.stop {
        SpuMfcStop::UnsourcedMainStorage { origin, .. } => {
            format!("{refused}: {}", unsourced_text(origin))
        }
        SpuMfcStop::Command { .. } | SpuMfcStop::TakenBack => refused.to_string(),
    }
}

#[cfg(test)]
#[path = "tests/stop_text_tests.rs"]
mod tests;
