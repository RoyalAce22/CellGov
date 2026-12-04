use super::*;

#[test]
fn bounded_count_accepts_one_and_the_cap() {
    assert_eq!(bounded_count("1", "n", 25).ok(), Some(1));
    assert_eq!(bounded_count("25", "n", 25).ok(), Some(25));
}

#[test]
fn bounded_count_refuses_zero() {
    assert!(matches!(
        bounded_count("0", "n", 25),
        Err(CliArgError::CountIsZero)
    ));
}

#[test]
fn bounded_count_refuses_one_past_the_cap_and_names_the_cap() {
    assert!(matches!(
        bounded_count("26", "n", 25),
        Err(CliArgError::CountTooLarge { got: 26, max: 25 })
    ));
}

#[test]
fn bounded_count_refuses_a_non_decimal_with_its_context() {
    match bounded_count("0x10", "runs", 25) {
        Err(CliArgError::CannotParseDecimal { context, raw, .. }) => {
            assert_eq!(context, "runs");
            assert_eq!(raw, "0x10");
        }
        other => panic!("expected CannotParseDecimal, got {other:?}"),
    }
}
