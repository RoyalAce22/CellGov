//! The navigation line under each command page's heading.

use super::*;
use crate::cli::reference::command_tree;

/// The navigation line of the page named `name`.
fn nav_of(pages: &[Page], name: &str) -> String {
    let page = pages
        .iter()
        .find(|page| page.name == name)
        .unwrap_or_else(|| panic!("no page named {name}"));
    page.body
        .lines()
        .find(|line| line.starts_with("[Command reference]"))
        .unwrap_or_else(|| panic!("{name} has no navigation line"))
        .to_string()
}

#[test]
fn a_command_page_links_the_json_page_only_when_it_shows_format() {
    let pages = render_pages(&command_tree());
    let cases = [
        ("explore.md", true),
        ("firmware.md", true),
        ("keys.md", false),
        ("status.md", true),
        ("title.md", true),
    ];
    for (name, links) in cases {
        assert_eq!(
            nav_of(&pages, name).contains("[JSON output](json.md)"),
            links,
            "{name}: JSON link presence"
        );
    }
}
