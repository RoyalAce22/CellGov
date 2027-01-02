use super::*;

fn hex_of(byte: u8, len: usize) -> String {
    format!("{byte:02x}").repeat(len)
}

/// The error of `keys show` with an empty `--vfs-root`, which does not resolve.
fn error_under_an_empty_root(path: Option<&str>) -> String {
    let args = ShowArgs {
        path: path.map(PathBuf::from),
        output: VfsOutput { output: None },
    };
    let globals = Globals {
        vfs_root: Some(PathBuf::new()),
        ..Globals::default()
    };
    run(&args, &globals).unwrap_err().to_string()
}

#[test]
fn a_named_vault_needs_no_vfs_root() {
    let error = error_under_an_empty_root(Some("no-such-vault.toml"));
    assert!(error.contains("no-such-vault.toml"), "{error}");
    let error = error_under_an_empty_root(None);
    assert!(error.contains("--vfs-root is empty"), "{error}");
}

#[test]
fn the_key_inventory_names_every_slot_and_what_the_decrypt_paths_still_lack() {
    let vault = KeyVault::parse(
        Path::new("k.txt"),
        format!(
            "pkg_aes = {}\nfrobnicate = {}\n",
            hex_of(0x11, 16),
            hex_of(0x12, 16)
        )
        .as_bytes(),
    )
    .expect("parse");
    let report = render_inventory(Path::new("k.txt"), &vault);
    assert!(report.starts_with("key vault: k.txt\n"), "{report}");
    assert!(
        report.contains("pkg_aes: 16 bytes, from k.txt:1"),
        "{report}"
    );
    for slot in Slot::ALL.iter().filter(|s| **s != Slot::PkgAes) {
        assert!(
            report.contains(&format!("{}: missing", slot.name())),
            "{slot}: {report}"
        );
    }
    assert!(report.contains("scepkg: 0 keyset(s)"), "{report}");
    assert!(
        report.contains("app: revisions (none), 0 unlabeled"),
        "{report}"
    );
    assert!(
        report.contains("lv2: versions (none), 0 unlabeled"),
        "{report}"
    );
    assert!(
        report.contains("app (no keyset), npdrm (no keyset), lv2 (no keyset)"),
        "{report}"
    );
    assert!(!report.contains("disc"), "{report}");
    assert!(report.contains("k.txt:2: name \"frobnicate\""), "{report}");
    assert!(
        report.contains("missing for decrypt: pup_hmac, "),
        "{report}"
    );
    assert!(!report.contains("decrypt paths: ready"), "{report}");
    assert!(
        !report.contains(&hex_of(0x11, 16)),
        "no key bytes: {report}"
    );
}
