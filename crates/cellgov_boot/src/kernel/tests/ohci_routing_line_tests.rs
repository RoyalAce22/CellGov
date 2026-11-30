//! The host bus line under InterruptRouting and OwnershipChange.

use cellgov_mem::{Line, RegisterWord};
use cellgov_ps3_abi::hw::ohci::{HC_INTERRUPT_OC, HC_INTERRUPT_RHSC};

use super::*;

/// The words of a file whose only known bits are the given status,
/// enable and InterruptRouting words.
fn words(
    status: RegisterWord,
    enable: RegisterWord,
    ir: Option<bool>,
) -> [RegisterWord; REGISTER_COUNT] {
    let mut words = [RegisterWord::UNKNOWN; REGISTER_COUNT];
    words[STATUS] = status;
    words[ENABLE] = enable;
    words[CONTROL] = match ir {
        Some(set) => RegisterWord {
            value: if set { HC_CONTROL_IR } else { 0 },
            known: HC_CONTROL_IR,
        },
        None => RegisterWord::UNKNOWN,
    };
    words
}

/// RHSC is pending: its status bit, its enable bit and MIE are known 1,
/// and every other status bit is a known 0.
fn rhsc_pending(ir: Option<bool>) -> [RegisterWord; REGISTER_COUNT] {
    words(
        RegisterWord::known(HC_INTERRUPT_RHSC),
        RegisterWord::known(HC_INTERRUPT_MIE | HC_INTERRUPT_RHSC),
        ir,
    )
}

#[test]
fn a_pending_source_raises_the_host_bus_line_only_while_interrupt_routing_is_a_known_zero() {
    let cases = [
        ("IR a known 0", Some(false), Line::High),
        ("IR a known 1", Some(true), Line::Low),
        ("IR unknown", None, Line::Unknown),
    ];
    for (name, ir, line) in cases {
        assert_eq!(request(&rhsc_pending(ir)), line, "{name}");
    }
}

#[test]
fn a_pending_ownership_change_alone_leaves_the_host_bus_line_low() {
    for ir in [Some(false), None] {
        let words = words(
            RegisterWord::known(HC_INTERRUPT_OC),
            RegisterWord::known(HC_INTERRUPT_MIE | HC_INTERRUPT_OC),
            ir,
        );
        assert_eq!(request(&words), Line::Low, "{ir:?}");
    }
}

#[test]
fn an_unknown_interrupt_routing_over_quiet_sources_leaves_the_line_low() {
    let words = words(
        RegisterWord::known(0),
        RegisterWord::known(HC_INTERRUPT_MIE | HC_INTERRUPT_RHSC),
        None,
    );
    assert_eq!(request(&words), Line::Low);
}
