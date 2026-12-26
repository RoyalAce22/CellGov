use super::*;

fn outer(names: &[&str]) -> Vec<TarEntry> {
    let entry = |name: &&str| TarEntry {
        name: (*name).to_owned(),
        data: Vec::new(),
    };
    names.iter().map(entry).collect()
}

fn names<'a>(entries: &[&'a TarEntry]) -> Vec<&'a str> {
    entries.iter().map(|entry| entry.name.as_str()).collect()
}

#[test]
fn each_entry_but_the_core_os_package_is_in_one_list_by_the_start_of_its_bare_name() {
    let outer = outer(&[
        "dev_flash_000.tar.aa",
        "dev_flash3_009.tar.aa",
        "CORE_OS_PACKAGE.pkg",
        "update/dev_flash_001.tar.aa",
        "update/dev_flash3_1234.tar",
        "dev_flash2_000.tar.aa",
        "dev_flash3.tar",
        "OLD_dev_flash_002.tar.aa",
        "BDPT_FIRMWARE_PACKAGE_1R.pkg",
        "dir/UNKNOWN.pkg",
        "update/UPL.xml.pkg",
    ]);
    let sorted = OuterPackages::sort(&outer).unwrap();
    assert_eq!(
        names(&sorted.dev_flash),
        ["dev_flash_000.tar.aa", "update/dev_flash_001.tar.aa"]
    );
    assert_eq!(
        names(&sorted.dev_flash3),
        ["dev_flash3_009.tar.aa", "update/dev_flash3_1234.tar"]
    );
    assert_eq!(
        sorted.not_installed,
        ["BDPT_FIRMWARE_PACKAGE_1R.pkg", "UPL.xml.pkg"]
    );
    assert_eq!(
        sorted.unknown,
        [
            "dev_flash2_000.tar.aa",
            "dev_flash3.tar",
            "OLD_dev_flash_002.tar.aa",
            "UNKNOWN.pkg",
        ]
    );
}

#[test]
fn a_pup_with_no_package_of_dev_flash_is_refused() {
    for entries in [&[][..], &["dev_flash3_000.tar", "UNKNOWN.pkg"]] {
        assert!(matches!(
            OuterPackages::sort(&outer(entries)),
            Err(FirmwareInstallError::NoDevFlashPackages)
        ));
    }
}
