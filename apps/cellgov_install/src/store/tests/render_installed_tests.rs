use super::*;

#[test]
fn an_empty_installed_list_renders_as_none() {
    assert_eq!(render_installed(&[]), "<none>");
}

#[test]
fn an_installed_list_renders_comma_separated() {
    let installed = ["base".to_string(), "02.51".to_string()];
    assert_eq!(render_installed(&installed), "base, 02.51");
}

#[test]
fn one_installed_version_renders_alone() {
    assert_eq!(render_installed(&["4.93".to_string()]), "4.93");
}
