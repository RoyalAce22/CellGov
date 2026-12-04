use super::tests::list;
use super::*;

#[test]
fn a_replay_with_no_difference_and_no_stop_is_clean() {
    assert!(DocumentedReplay::default().is_clean());
}

#[test]
fn a_stopped_vector_leaves_the_replay_unclean() {
    let mut vector = list()[0].clone();
    vector.inputs.push((Location::Gpr(40), 0));
    let replay = replay_documented(std::slice::from_ref(&vector));
    assert_eq!((replay.stopped.len(), replay.differences.len()), (1, 0));
    assert!(!replay.is_clean());
}

#[test]
fn a_flipped_documented_bit_is_a_difference_under_the_component_mask() {
    let mut vectors = list().to_vec();
    let (vector, component) = vectors
        .iter_mut()
        .find_map(|v| {
            let id = v.id.clone();
            v.expected
                .iter_mut()
                .find(|c| matches!(c.verdict, Verdict::Value { .. }))
                .map(|c| (id, c))
        })
        .expect("a documented component");
    let Verdict::Value { value, citation } = component.verdict else {
        unreachable!("found by its verdict")
    };
    let mask = component.mask;
    let flipped = value ^ (mask & mask.wrapping_neg());
    component.verdict = Verdict::Value {
        value: flipped,
        citation,
    };
    let name = component.name.clone();
    let replay = replay_documented(&vectors);
    assert!(!replay.is_clean());
    let difference = replay
        .differences
        .iter()
        .find(|d| d.vector == vector && d.component == name)
        .expect("the flipped component differs");
    assert_eq!(difference.mask, mask);
    assert_eq!(difference.expected, flipped & mask);
}
