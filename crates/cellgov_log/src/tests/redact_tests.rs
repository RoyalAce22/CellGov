//! Every IP address is a documentation address (RFC 5737), and every other
//! identifier is made up.

use super::*;

#[test]
fn identifiers_in_a_row_after_both_labels_are_all_masked() {
    let page = concat!(
        "<tr><th>IDPS</th><th>PSID</th></tr>",
        "<tr><td>0000000100850009141C2F2E3D4A5B6C</td>",
        "<td>7A6B5C4D3E2F1A0B9C8D7E6F5A4B3C2D</td></tr>",
    );
    let stored = redact(page);
    assert_eq!(stored.matches(MASKED_ID).count(), 2, "{stored}");
    assert!(!stored.contains("7A6B5C4D3E2F1A0B"), "{stored}");
}

#[test]
fn a_hash_with_no_identifier_label_before_it_is_kept() {
    let sha = "a".repeat(64);
    assert_eq!(redact(&format!("frame {sha}")), format!("frame {sha}"));
    assert_eq!(redact("IDPS unavailable"), "IDPS unavailable");
}

#[test]
fn a_mac_shape_inside_a_longer_token_is_kept() {
    assert_eq!(redact("x00:1F:A7:12:34:56"), "x00:1F:A7:12:34:56");
    assert_eq!(redact("00:1F:A7:12:34:567"), "00:1F:A7:12:34:567");
    assert_eq!(redact("00:1F-A7:12:34:56"), "00:1F-A7:12:34:56");
    assert_eq!(redact("[00:1F:A7:12:34:56]"), "[<mac>]");
}

#[test]
fn a_pasv_reply_keeps_its_port_fields_and_masks_its_host() {
    assert_eq!(
        redact("227 Entering Passive Mode (192,0,2,7,130,248)"),
        "227 Entering Passive Mode (<host>,130,248)"
    );
    assert_eq!(
        redact("227 Entering Passive Mode (192, 0, 2, 7, 130, 248)."),
        "227 Entering Passive Mode (<host>, 130, 248)."
    );
    assert_eq!(
        redact("227 Entering Passive Mode 198,51,100,4,4,1"),
        "227 Entering Passive Mode <host>,4,1"
    );
}

#[test]
fn a_port_command_keeps_its_port_fields_and_masks_its_host() {
    assert_eq!(redact("PORT 192,0,2,7,4,1"), "PORT <host>,4,1");
}

#[test]
fn a_dotted_address_is_masked_and_its_port_kept() {
    assert_eq!(
        redact("status page unanswered: connect to 192.0.2.7:80: refused"),
        "status page unanswered: connect to <host>:80: refused"
    );
    assert_eq!(redact("EPRT |1|198.51.100.4|6275|"), "EPRT |1|<host>|6275|");
    assert_eq!(
        redact("the console is 192.0.2.7."),
        "the console is <host>."
    );
}

#[test]
fn numbers_that_are_not_an_address_are_kept() {
    for text in [
        "229 Entering Extended Passive Mode (|||6446|)",
        "webman 1.47.48t, firmware 4.93, cobra 8.5",
        "version 1.2.3.4.5",
        "v192.0.2.7",
        "256.0.2.7",
        "1,2,3,4,5,6,7",
        "1,2,3,4,5",
        "(192,0,2,7,256,1)",
    ] {
        assert_eq!(redact(text), text);
    }
}
