use super::constants::{Constants, Marks};

#[test]
fn a_join_takes_the_stepped_slots_that_the_path_brings() {
    let mut path = Constants::default();
    let mut joined = Marks::default();
    // This join takes the flags of a path with no slot. A change that the next
    // join reports then comes only from the new slot.
    joined.join(&path);
    path.marks.lr_stepped_slots.insert((16, 8));
    assert!(joined.join(&path), "the join reports no change");
    assert_eq!(joined.lr_stepped_slots, path.marks.lr_stepped_slots);
    assert!(!joined.join(&path));
}

#[test]
fn a_join_reports_a_change_for_a_copy_slot_that_only_the_new_path_brings() {
    let mut path = Constants::default();
    let mut joined = Marks::default();
    // This join takes the flags of a path with no slot. A change that the next
    // join reports then comes only from the new slot.
    joined.join(&path);
    path.marks.lr_copy_slots.insert((16, 8));
    assert!(joined.join(&path), "the join reports no change");
    assert_eq!(joined.lr_copy_slots, path.marks.lr_copy_slots);
}
