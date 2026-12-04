use super::capture_identity_refusal;
use cellgov_compare::{AppVersion, FirmwareIdentity, GameIdentity, RunIdentity};

fn identity(firmware: Option<&str>, game: Option<&str>) -> RunIdentity {
    RunIdentity {
        firmware: firmware.map(|version| FirmwareIdentity {
            version: version.to_string(),
            image_version: format!("image-{version}"),
            pup_sha256: format!("sha-{version}"),
        }),
        game: game.map(|version| GameIdentity {
            title_id: "TEST00001".to_string(),
            version: version.to_string(),
            app_version: Some(AppVersion::AppVer("01.00".to_string())),
        }),
        ..RunIdentity::default()
    }
}

#[test]
fn matching_capture_identity_is_accepted() {
    let selected = identity(Some("4.93"), Some("base"));
    assert_eq!(
        capture_identity_refusal("cg.json", &selected, &selected),
        None
    );
}

#[test]
fn absent_capture_halves_remain_compatible() {
    let captured = RunIdentity::default();
    let selected = identity(Some("4.93"), Some("base"));
    assert_eq!(
        capture_identity_refusal("cg.json", &captured, &selected),
        None
    );
}

#[test]
fn a_different_identity_half_is_refused_by_name() {
    let cases = [
        (
            "a different firmware",
            identity(Some("4.91"), Some("base")),
            identity(Some("4.93"), Some("base")),
            "firmware identity",
        ),
        (
            "a different game version",
            identity(Some("4.93"), Some("base")),
            identity(Some("4.93"), Some("update:01.01")),
            "game identity",
        ),
    ];
    for (name, captured, selected, half) in cases {
        let refusal = capture_identity_refusal("cg.json", &captured, &selected)
            .unwrap_or_else(|| panic!("{name}: the capture is refused"));
        assert!(refusal.contains("cg.json"), "{name}: {refusal}");
        assert!(refusal.contains(half), "{name}: lacks {half:?}: {refusal}");
    }
}
