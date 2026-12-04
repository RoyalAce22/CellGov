use super::*;

fn scope(
    start: Option<u32>,
    count: Option<u64>,
    shard: Option<u32>,
    shards: Option<u32>,
) -> WordScopeArgs {
    WordScopeArgs {
        start,
        count,
        shard,
        shards,
    }
}

#[test]
fn a_full_scope_with_no_shard_flags_is_the_whole_word_space() {
    let domain = scope(None, None, None, None)
        .domain(true)
        .expect("flags accepted")
        .expect("domain accepted");
    assert_eq!((domain.first, domain.count), (0, 1 << 32));
}

#[test]
fn a_bounded_scope_starts_at_zero_unless_start_is_given() {
    let from_zero = scope(None, Some(5), None, None)
        .domain(false)
        .expect("flags accepted")
        .expect("domain accepted");
    assert_eq!((from_zero.first, from_zero.count), (0, 5));
    let from_start = scope(Some(0x10), Some(5), None, None)
        .domain(false)
        .expect("flags accepted")
        .expect("domain accepted");
    assert_eq!((from_start.first, from_start.count), (0x10, 5));
}

#[test]
fn a_full_scope_refuses_start() {
    assert!(matches!(
        scope(Some(1), None, None, None).domain(true),
        Err(FuzzCliError::Invalid("start is bounded-only"))
    ));
}

#[test]
fn a_bounded_scope_refuses_either_shard_flag() {
    for (shard, shards) in [(Some(0), None), (None, Some(2))] {
        assert!(matches!(
            scope(None, Some(1), shard, shards).domain(false),
            Err(FuzzCliError::Invalid("shard is full-only"))
        ));
    }
}

#[test]
fn a_bounded_scope_requires_count() {
    assert!(matches!(
        scope(None, None, None, None).domain(false),
        Err(FuzzCliError::Invalid("count is required"))
    ));
}

#[test]
fn a_domain_refusal_is_returned_inside_for_the_caller_to_map() {
    assert!(matches!(
        scope(None, None, Some(4), Some(4)).domain(true),
        Ok(Err(RawDecodeError::Shard {
            index: 4,
            shards: 4
        }))
    ));
}
