//! `log_invariant_break` keeps the first break and counts every break.

use crate::host::Lv2Host;

/// The site and the details of the first break of `host`, and its count.
fn first_break(host: &Lv2Host) -> Option<(&'static str, String, usize)> {
    let first = host.observability().first_invariant_break()?;
    Some((first.broken.site, first.broken.details, first.count))
}

#[test]
fn the_reported_break_has_the_first_site_its_details_and_the_total() {
    let mut host = Lv2Host::new();
    assert_eq!(
        first_break(&host),
        None,
        "a run that broke no invariant gives the driver no break to report"
    );

    let details = "thread 7 not in table";
    host.log_invariant_break("sync.wake", format_args!("{details}"));
    assert_eq!(
        first_break(&host),
        Some(("sync.wake", details.to_owned(), 1))
    );

    host.log_invariant_break("prx.load", format_args!("second"));
    assert_eq!(
        first_break(&host),
        Some(("sync.wake", details.to_owned(), 2)),
        "the report keeps the first break's site and details, and counts every break"
    );
    assert_eq!(host.invariant_break_site_count("prx.load"), 1);
}

#[path = "pending_invariant_break_tests.rs"]
mod pending;

#[test]
fn clear_observability_rearms_the_first_break_with_the_count() {
    let mut host = Lv2Host::new();
    host.log_invariant_break("test.before", format_args!("one"));
    host.clear_observability();
    assert_eq!(
        first_break(&host),
        None,
        "the clear takes the break, so there is none left to report"
    );

    host.log_invariant_break("test.after", format_args!("two"));
    assert_eq!(
        first_break(&host),
        Some(("test.after", "two".to_owned(), 1)),
        "the clear resets the break and the count together; a count that \
         survived it would name this break as the first of a wider total"
    );
    assert_eq!(host.drain_pending_invariant_breaks().count(), 2);
}
