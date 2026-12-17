use super::*;

const OVERRIDE: ConsoleIdentityOverride = ConsoleIdentityOverride {
    product_code: 0x84,
    product_sub_code: 8,
    mac_address: 0x0200_0000_00AB,
};

#[test]
fn the_text_form_round_trips_and_spells_the_mac_address_with_colons() {
    let text = OVERRIDE.to_string();
    assert_eq!(text, "0x84,0x8,02:00:00:00:00:ab");
    assert_eq!(text.parse::<ConsoleIdentityOverride>(), Ok(OVERRIDE));
}

#[test]
fn decimal_codes_and_an_upper_case_mac_address_parse() {
    assert_eq!("132,8,02:00:00:00:00:AB".parse(), Ok(OVERRIDE));
}

#[test]
fn each_malformed_text_is_refused_with_its_reason() {
    let fields = |text: &str| ConsoleIdentityParseError::Fields {
        text: text.to_string(),
    };
    let code = |field, value: &str| ConsoleIdentityParseError::Code {
        field,
        value: value.to_string(),
    };
    let mac = |value: &str| ConsoleIdentityParseError::MacAddress {
        value: value.to_string(),
    };
    let cases = [
        ("", fields("")),
        ("0x84,8", fields("0x84,8")),
        (
            "0x84,8,02:00:00:00:00:01,1",
            fields("0x84,8,02:00:00:00:00:01,1"),
        ),
        ("+132,8,02:00:00:00:00:01", code("product code", "+132")),
        (
            "0x10000,8,02:00:00:00:00:01",
            code("product code", "0x10000"),
        ),
        ("0x84,-1,02:00:00:00:00:01", code("product sub code", "-1")),
        (
            "0x84,0x+8,02:00:00:00:00:01",
            code("product sub code", "0x+8"),
        ),
        ("0x84,8,02:00:00:00:01", mac("02:00:00:00:01")),
        ("0x84,8,02:00:00:00:00:001", mac("02:00:00:00:00:001")),
        ("0x84,8,02-00-00-00-00-01", mac("02-00-00-00-00-01")),
        ("0x84,8,02:00:00:00:00:+1", mac("02:00:00:00:00:+1")),
    ];
    assert_eq!(cases.len(), 11);
    for (text, refusal) in cases {
        assert_eq!(
            text.parse::<ConsoleIdentityOverride>(),
            Err(refusal),
            "{text:?}"
        );
    }
}

#[test]
fn the_wire_form_is_the_text_form() {
    let json = serde_json::to_string(&OVERRIDE).unwrap();
    assert_eq!(json, r#""0x84,0x8,02:00:00:00:00:ab""#);
    assert_eq!(
        serde_json::from_str::<ConsoleIdentityOverride>(&json).unwrap(),
        OVERRIDE
    );
    let refused = serde_json::from_str::<ConsoleIdentityOverride>(r#""0x84,8""#).unwrap_err();
    assert!(
        refused
            .to_string()
            .starts_with(r#""0x84,8" is not <product code>,"#),
        "{refused}"
    );
}
