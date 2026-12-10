//! The data-free halves of the data-feature suites: the title walks of
//! the installed-title suites, driven with built inputs.
//!
//! The suites that read the external data stay behind their features;
//! these checks run on a fresh clone.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: .unwrap() panics on unexpected failure are the right behavior"
)]

use cellgov_ps3_abi::format::sce::BDJ_SELF_PROGRAM_AUTHORITY_ID;

#[path = "common/registry.rs"]
mod registry;
use registry::{ReferenceCell, TitleUnderTest};

#[path = "common/title_suite_checks.rs"]
mod title_suite_checks;
use title_suite_checks::{by_cost_from, check_titles, AuthorityWitness};

fn title(short_name: &str, pending: Option<&str>) -> TitleUnderTest {
    TitleUnderTest {
        short_name: short_name.to_string(),
        content_id: format!("TEST-{short_name}"),
        max_steps: 1,
        system_ver: Some("1.50".to_string()),
        reference: ReferenceCell {
            fw: "1.50".to_string(),
            game_ver: Some("base".to_string()),
            pending: pending.map(str::to_string),
        },
    }
}

fn witness(force_system_authid: bool) -> AuthorityWitness {
    AuthorityWitness {
        program_authority_id: if force_system_authid {
            BDJ_SELF_PROGRAM_AUTHORITY_ID
        } else {
            1
        },
        authid_source: "self".to_string(),
        lwmutex_unknown_locks: u64::from(force_system_authid),
    }
}

#[test]
fn pending_cell_is_set_aside_while_runnable_sibling_executes() {
    let titles = [
        title("pending", Some("known boot refusal")),
        title("runnable", None),
    ];
    let mut calls = Vec::new();

    check_titles(&titles, |title, forced| {
        calls.push((title.short_name.clone(), forced));
        Some(witness(forced))
    });

    assert_eq!(
        calls,
        [
            ("runnable".to_string(), false),
            ("runnable".to_string(), true)
        ]
    );
}

#[test]
#[should_panic(
    expected = "installed-title-tests is enabled but none of the 2 registered title(s) is installed"
)]
fn only_pending_or_uninstalled_cells_fail_the_anti_vacuity_floor() {
    let titles = [
        title("pending", Some("known boot refusal")),
        title("uninstalled", None),
    ];

    check_titles(&titles, |_, _| None);
}

#[test]
fn pending_cells_are_set_aside_before_their_anchors_are_read() {
    let titles = vec![
        title("pending", Some("no anchor by contract")),
        title("later", None),
        title("earlier", None),
    ];
    let mut read = Vec::new();

    let sorted = by_cost_from(titles, |title| {
        read.push(title.short_name.clone());
        if title.short_name == "earlier" {
            10
        } else {
            20
        }
    });

    assert_eq!(read, ["later", "earlier"]);
    assert_eq!(
        sorted
            .iter()
            .map(|(_, title)| title.short_name.as_str())
            .collect::<Vec<_>>(),
        ["earlier", "later"]
    );
}
