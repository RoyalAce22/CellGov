use cellgov_install::keys::KeyVaultError;

use super::*;
use crate::cli::store::scratch::scratch;

fn hex_of(byte: u8, len: usize) -> String {
    format!("{byte:02x}").repeat(len)
}

#[test]
fn an_import_of_a_directory_of_disc_keys_is_refused_in_the_command_wording() {
    let dir = scratch();
    let source = dir.join("dkeys");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("Some Game (USA).dkey"), hex_of(0xD1, 16)).unwrap();
    let store = dir.join("store");

    let err = StoreCliError::from(
        import_into(&source, &store, false).expect_err("no slot takes a disc key"),
    );
    let text = err.to_string();
    assert!(
        text.starts_with(&format!(
            "keys import: {} holds no scalar key",
            source.display()
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!("run `keys show {}`", source.display())),
        "{text}"
    );
    assert!(!text.contains("disc key"), "{text}");
}

#[test]
fn a_refused_merge_keeps_the_vault_wording() {
    let dir = scratch();
    let store = dir.join("store");
    let first = dir.join("first.txt");
    let other = dir.join("other.txt");
    std::fs::write(&first, format!("pkg_aes = {}\n", hex_of(0x11, 16))).unwrap();
    std::fs::write(&other, format!("pkg_aes = {}\n", hex_of(0x12, 16))).unwrap();
    import_into(&first, &store, false).expect("first import");

    let err = StoreCliError::from(import_into(&other, &store, false).expect_err("conflict"));
    assert!(
        matches!(err, StoreCliError::Keys(KeyVaultError::Conflict { .. })),
        "got {err:?}"
    );
    assert!(
        err.to_string()
            .starts_with("pkg_aes is given twice with different values: "),
        "{err}"
    );
}
