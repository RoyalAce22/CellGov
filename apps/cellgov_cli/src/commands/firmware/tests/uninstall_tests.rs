use super::*;

#[test]
fn a_firmware_version_no_declared_cell_names_is_not_anchored() {
    assert!(cells_anchored_on("0.00-no-such-firmware")
        .expect("the committed registry loads")
        .is_empty());
}

#[test]
fn an_absent_registry_or_fixture_directory_does_not_read_as_no_anchor() {
    let root = crate::paths::workspace_root();
    let absent = Path::new(env!("CARGO_MANIFEST_DIR")).join("no_such_directory");
    for (root, registry, named) in [
        (root.as_path(), absent.as_path(), absent.clone()),
        (
            absent.as_path(),
            registry_dir().as_path(),
            crate::paths::fixtures_dir(&absent),
        ),
    ] {
        let answer = cells_anchored_under(root, registry, "4.93");
        let Err(ManifestError::Io { path, .. }) = answer else {
            panic!("{}: got {answer:?}", named.display());
        };
        assert_eq!(path, named);
    }
}

#[test]
fn every_committed_anchor_names_its_firmware_to_the_gate() {
    let registry = TitleRegistry::scan_dir(&registry_dir()).expect("the committed registry loads");
    let root = crate::paths::workspace_root();
    let mut anchors = 0usize;
    for title in registry.iter() {
        for cell in &title.matrix {
            if !crate::paths::boot_anchor_path(&root, &title.content_id, &cell.key).is_file() {
                continue;
            }
            anchors += 1;
            let named = cells_anchored_on(&cell.key.fw).expect("the committed registry loads");
            assert!(
                named.contains(&format!("{} {}", title.short_name, cell.key.label())),
                "{} {} has an anchor the gate does not name: {named:?}",
                title.short_name,
                cell.key.label()
            );
        }
    }
    assert!(anchors > 0, "the committed fixtures hold no boot anchor");
}
