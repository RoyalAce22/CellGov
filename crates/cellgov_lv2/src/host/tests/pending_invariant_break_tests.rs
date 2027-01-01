//! The breaks that the host holds until the runtime takes them.

use crate::host::Lv2Host;

#[test]
fn each_pending_break_has_its_own_details_and_says_whether_it_is_the_first_at_its_site() {
    let mut host = Lv2Host::new();
    for (site, details) in [("test.a", "one"), ("test.b", "two"), ("test.a", "three")] {
        host.log_invariant_break(site, format_args!("{details}"));
    }
    let pending: Vec<_> = host
        .pending_invariant_breaks()
        .iter()
        .map(|broken| (broken.site, broken.details.as_str(), broken.first_at_site))
        .collect();
    assert_eq!(
        pending,
        [
            ("test.a", "one", true),
            ("test.b", "two", true),
            ("test.a", "three", false),
        ]
    );
}
