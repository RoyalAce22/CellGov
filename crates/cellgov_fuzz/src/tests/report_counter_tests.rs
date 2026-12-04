use super::*;

#[test]
fn tally_counts_each_key_once_per_call() {
    let mut map = BTreeMap::new();
    tally(&mut map, 3u8, "effect class").unwrap();
    tally(&mut map, 5u8, "effect class").unwrap();
    tally(&mut map, 3u8, "effect class").unwrap();

    assert_eq!(map, BTreeMap::from([(3u8, 2), (5u8, 1)]));
}

#[test]
fn tally_overflow_names_the_counter_and_keeps_the_count() {
    let mut map = BTreeMap::from([(1u8, u64::MAX)]);

    assert_eq!(
        tally(&mut map, 1u8, "effect class"),
        Err(InvariantError::CounterOverflow {
            counter: "effect class"
        })
    );
    assert_eq!(map, BTreeMap::from([(1u8, u64::MAX)]));
}

#[test]
fn add_adds_the_amount_and_refuses_an_overflow_without_writing() {
    let mut total = 5;
    add(&mut total, 3, "executed steps").unwrap();
    assert_eq!(total, 8);

    let mut full = u64::MAX - 1;
    assert_eq!(
        add(&mut full, 2, "executed steps"),
        Err(InvariantError::CounterOverflow {
            counter: "executed steps"
        })
    );
    assert_eq!(full, u64::MAX - 1);
}
