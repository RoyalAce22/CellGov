use super::*;

use serde_json::Value;

use crate::cli::store::read::model::{
    BaseDoc, CoreOsDoc, DivergenceDoc, KernelCoverageEntryDoc, PupMismatchDoc, UpdateDoc,
    STORE_FORMAT_VERSION,
};

/// A directory that no host has. The store is below it, and so is a directory
/// beside the store.
const INVENTED: &str = if cfg!(windows) {
    r"Q:\invented owner"
} else {
    "/invented owner"
};

fn invented(below: &[&str]) -> String {
    let path = below
        .iter()
        .fold(Path::new(INVENTED).to_path_buf(), |path, name| {
            path.join(name)
        });
    path.display().to_string()
}

fn store() -> String {
    invented(&["my store"])
}

/// The text of an error about `file` in the store.
fn error(file: &str) -> Option<String> {
    let path = invented(&["my store", "sub", file]);
    Some(format!("read {path}: refused"))
}

fn masked_error(file: &str) -> String {
    format!("read <vfs>/sub/{file}: refused")
}

fn firmware() -> FirmwareDoc {
    FirmwareDoc {
        version: "4.93".to_string(),
        entry_dir: "firmware/4.93".to_string(),
        record: None,
        pup_sha256: String::new(),
        image_version: None,
        modules: None,
        manifest_error: error("manifest"),
        core_os: Some(CoreOsDoc {
            kernel: None,
            omission: error("omission"),
            files: Vec::new(),
        }),
    }
}

fn title() -> TitleDoc {
    TitleDoc {
        title_id: "TEST00000".to_string(),
        short_name: None,
        display_name: None,
        base: Some(BaseDoc {
            version: String::new(),
            version_key: None,
            param_sfo_error: error("base"),
            dir: "dev_hdd0/game/TEST00000".to_string(),
            tree: "game".to_string(),
            distribution: "psn-hdd".to_string(),
            source_sha256: String::new(),
            system_ver: None,
            shipped_firmware: None,
            record: None,
        }),
        ships_in_firmware: false,
        updates: vec![UpdateDoc {
            version: "01.01".to_string(),
            version_key: None,
            param_sfo_error: error("update"),
            dir: "titles/TEST00000/updates/01.01/game".to_string(),
            source_sha256: String::new(),
            min_system_ver: None,
            system_ver: None,
            record: None,
        }],
        anchors: Vec::new(),
    }
}

fn verified() -> VerifiedEntryDoc {
    VerifiedEntryDoc {
        entry: "base".to_string(),
        matched: 0,
        divergences: vec![DivergenceDoc {
            path: "firmware/4.93/a.sprx".to_string(),
            kind: "no-image".to_string(),
            expected: None,
            found: None,
            reason: error("reason"),
        }],
        kernel_omission: error("kernel"),
        hypervisor_omission: error("hypervisor"),
    }
}

fn json<T: StoreDoc>(doc: &T) -> Value {
    let text = to_json(Path::new(&store()), doc).expect("a document");
    assert!(!text.contains("invented"), "{text}");
    serde_json::from_str(&text).expect("JSON")
}

#[test]
fn no_field_of_a_document_names_a_directory_of_the_host() {
    let format_version = STORE_FORMAT_VERSION;
    let firmware_rows = [
        ("/firmware/0/manifest_error", masked_error("manifest")),
        ("/firmware/0/core_os/omission", masked_error("omission")),
        ("/firmware/0/entry_dir", "firmware/4.93".to_string()),
    ];
    let title_rows = [
        ("/titles/0/base/param_sfo_error", masked_error("base")),
        (
            "/titles/0/updates/0/param_sfo_error",
            masked_error("update"),
        ),
        ("/titles/0/base/dir", "dev_hdd0/game/TEST00000".to_string()),
    ];
    let store_row = [("/store", "<vfs>".to_string())];
    let rows = [
        (
            "status",
            json(&StatusDoc {
                format_version,
                store: store(),
                store_moved: true,
                store_bytes: 0,
                unreadable_paths: 0,
                firmware: vec![firmware()],
                titles: vec![title()],
            }),
            [&store_row[..], &firmware_rows, &title_rows].concat(),
        ),
        (
            "firmware list",
            json(&FirmwareListDoc {
                format_version,
                store: store(),
                store_moved: true,
                firmware: vec![firmware()],
            }),
            [&store_row[..], &firmware_rows].concat(),
        ),
        (
            "title list",
            json(&TitleListDoc {
                format_version,
                store: store(),
                store_moved: true,
                titles: vec![title()],
            }),
            [&store_row[..], &title_rows].concat(),
        ),
        (
            "verify",
            json(&VerifyDoc {
                format_version,
                store: store(),
                store_moved: true,
                subject: "4.93".to_string(),
                entries: vec![verified()],
                clean: false,
            }),
            vec![
                ("/store", "<vfs>".to_string()),
                ("/entries/0/kernel_omission", masked_error("kernel")),
                ("/entries/0/hypervisor_omission", masked_error("hypervisor")),
                ("/entries/0/divergences/0/reason", masked_error("reason")),
                (
                    "/entries/0/divergences/0/path",
                    "firmware/4.93/a.sprx".to_string(),
                ),
            ],
        ),
        (
            "verify-pups",
            json(&PupVerifyDoc {
                format_version,
                pup_directory: invented(&["all pups"]),
                present: Vec::new(),
                missing: Vec::new(),
                mismatched: vec![PupMismatchDoc {
                    subject: "a.PUP".to_string(),
                    kind: "invalid-pup".to_string(),
                    fw: None,
                    expected: Vec::new(),
                    found: None,
                    reason: error("pup"),
                }],
                installed: vec![verified()],
                clean: false,
            }),
            vec![
                ("/pup_directory", "<path>/all pups".to_string()),
                ("/mismatched/0/reason", masked_error("pup")),
                ("/installed/0/kernel_omission", masked_error("kernel")),
            ],
        ),
        (
            "kernels",
            json(&KernelCoverageDoc {
                format_version,
                store: store(),
                store_moved: true,
                vault: invented(&["secrets", "keys.toml"]),
                entries: vec![KernelCoverageEntryDoc {
                    version: "4.93".to_string(),
                    state: "unreadable".to_string(),
                    detail: error("detail"),
                    kernel_version: None,
                    elf_bytes: None,
                    elf_sha256: None,
                }],
            }),
            vec![
                ("/store", "<vfs>".to_string()),
                ("/vault", "<path>/keys.toml".to_string()),
                ("/entries/0/detail", masked_error("detail")),
            ],
        ),
    ];
    for (row, doc, fields) in rows {
        for (field, expected) in fields {
            let found = doc.pointer(field).and_then(Value::as_str);
            assert_eq!(found, Some(&*expected), "{row}: {field}: {doc}");
        }
    }
}
