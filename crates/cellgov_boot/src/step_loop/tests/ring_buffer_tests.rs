//! `Ring<T, N>`: push, saturation, and oldest-first read-back.

use super::*;

/// Pushes `pushes` into a new `Ring<u64, N>` and returns its fill count and read-back.
fn read_back<const N: usize>(pushes: &[u64]) -> (usize, Vec<u64>) {
    let mut ring: Ring<u64, N> = Ring::new();
    for &pc in pushes {
        ring.push(pc);
    }
    (ring.filled(), ring.iter().collect())
}

/// One read-back case: name, capacity-bound pusher, pushes, expected fill count, expected read-back.
type ReadBackCase = (
    &'static str,
    fn(&[u64]) -> (usize, Vec<u64>),
    &'static [u64],
    usize,
    &'static [u64],
);

const READ_BACK_CASES: &[ReadBackCase] = &[
    (
        "an empty ring reads back nothing",
        read_back::<4>,
        &[],
        0,
        &[],
    ),
    (
        "a partial ring reads back in push order",
        read_back::<4>,
        &[10, 20],
        2,
        &[10, 20],
    ),
    (
        "a wrapped ring drops the oldest and reads oldest first",
        read_back::<3>,
        &[1, 2, 3, 4, 5],
        3,
        &[3, 4, 5],
    ),
];

#[test]
fn a_ring_reads_back_as_each_case_expects() {
    assert_eq!(READ_BACK_CASES.len(), 3);
    for &(name, push_all, pushes, filled, expected) in READ_BACK_CASES {
        assert_eq!(
            push_all(pushes),
            (filled, expected.to_vec()),
            "case `{name}`: pushes {pushes:?}"
        );
    }
}

#[test]
fn a_default_ring_is_empty() {
    let ring: Ring<u64, 4> = Ring::default();
    assert_eq!(ring.filled(), 0);
    assert_eq!(ring.iter().count(), 0);
}

#[test]
fn a_ring_saturates_at_exactly_its_capacity() {
    let mut ring: Ring<u64, 3> = Ring::new();
    for pc in [1, 2, 3] {
        ring.push(pc);
    }
    assert_eq!(ring.filled(), 3);
    assert_eq!(ring.iter().collect::<Vec<_>>(), vec![1, 2, 3]);
    ring.push(4);
    assert_eq!(ring.filled(), 3, "filled never exceeds N");
    assert_eq!(ring.iter().collect::<Vec<_>>(), vec![2, 3, 4]);
}

#[test]
fn a_tuple_ring_keeps_both_halves_of_each_entry() {
    let mut ring: Ring<(u64, u64), 2> = Ring::new();
    ring.push((0x10, 0x1000));
    ring.push((0x11, 0x1004));
    ring.push((0x12, 0x1008));
    assert_eq!(
        ring.iter().collect::<Vec<_>>(),
        vec![(0x11, 0x1004), (0x12, 0x1008)]
    );
}
