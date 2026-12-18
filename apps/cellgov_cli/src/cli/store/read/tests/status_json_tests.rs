use super::*;

use crate::cli::store::read::model::{BaseDoc, FirmwareDoc, STORE_FORMAT_VERSION};

/// The fields `store_summary` in `.github/ci.sh` reads for the data-run
/// ledger, held at the names and the version it checks.
#[test]
fn the_json_document_keeps_the_fields_the_data_ledger_reads() {
    let firmware = FirmwareDoc {
        version: "4.93".to_string(),
        entry_dir: "firmware/4.93".to_string(),
        record: None,
        pup_sha256: "ab".repeat(32),
        image_version: None,
        modules: None,
        manifest_error: None,
        core_os: None,
    };
    let declared = TitleDoc {
        title_id: "TEST00000".to_string(),
        short_name: None,
        display_name: None,
        ships_in_firmware: true,
        base: None,
        updates: Vec::new(),
        anchors: Vec::new(),
    };
    let installed = TitleDoc {
        title_id: "TEST00001".to_string(),
        short_name: None,
        display_name: None,
        ships_in_firmware: false,
        base: Some(BaseDoc {
            version: "01.00".to_string(),
            version_key: None,
            param_sfo_error: None,
            dir: "dev_hdd0/game/TEST00001".to_string(),
            tree: "game".to_string(),
            distribution: "psn-hdd".to_string(),
            source_sha256: "cd".repeat(32),
            system_ver: None,
            shipped_firmware: None,
            record: None,
        }),
        updates: Vec::new(),
        anchors: Vec::new(),
    };
    let doc = StatusDoc {
        format_version: STORE_FORMAT_VERSION,
        store: "vfs".to_string(),
        store_bytes: 0,
        unreadable_paths: 0,
        firmware: vec![firmware],
        titles: vec![declared, installed],
    };
    let json = serde_json::to_value(&doc).unwrap();
    assert_eq!(json["format_version"], 2);
    assert_eq!(json["firmware"][0]["version"], "4.93");
    let title = &json["titles"][0];
    assert_eq!(title["title_id"], "TEST00000");
    assert_eq!(title["ships_in_firmware"], true);
    assert_eq!(title["updates"], serde_json::json!([]));
    assert_eq!(
        title.get("base"),
        None,
        "a title with no base omits the key"
    );
    // The ledger counts a title as installed by the key's presence, so
    // a renamed key would drop every title that holds a base alone.
    assert!(
        json["titles"][1].get("base").is_some(),
        "a title with a base carries the key"
    );
}
