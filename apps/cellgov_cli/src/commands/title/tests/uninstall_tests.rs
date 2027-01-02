use super::*;

/// Placeholder identity: this case names no installed content.
const SYNTHETIC_TITLE_ID: &str = "TEST00000";

fn args(ver: Option<&str>, updates: bool, all: bool) -> UninstallArgs {
    UninstallArgs {
        title_id: SYNTHETIC_TITLE_ID.to_string(),
        ver: ver.map(str::to_string),
        updates,
        all,
        verify: false,
        keep_rap: false,
        force: false,
        dry_run: false,
        output: VfsOutput { output: None },
    }
}

#[test]
fn the_flags_select_the_scope_they_name() {
    assert_eq!(args(None, false, false).scope(), UninstallScope::Base);
    assert_eq!(args(None, true, false).scope(), UninstallScope::Updates);
    assert_eq!(args(None, false, true).scope(), UninstallScope::All);
    assert_eq!(
        args(Some("02.51"), false, false).scope(),
        UninstallScope::Update("02.51".to_string())
    );
}

#[test]
fn the_base_version_key_names_the_base_entry() {
    assert_eq!(
        args(Some(cellgov_boot::manifest::BASE_GAME_VER), false, false).scope(),
        UninstallScope::Base
    );
}
