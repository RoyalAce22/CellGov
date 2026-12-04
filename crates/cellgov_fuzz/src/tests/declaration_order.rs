//! The ordering check that each ordered fuzz enum's test calls with its own
//! declared variants.

use std::fmt::Debug;

/// Asserts that `declared`, reversed and then sorted, is `declared` again.
///
/// The failure message names the enum type, so the caller's test does not
/// need its own message.
pub(crate) fn assert_orders_by_declaration<T: Ord + Copy + Debug>(declared: &[T]) {
    let mut reversed = declared.to_vec();
    reversed.reverse();
    reversed.sort();

    assert_eq!(
        reversed,
        declared,
        "{} does not sort in declaration order",
        std::any::type_name::<T>()
    );
}
