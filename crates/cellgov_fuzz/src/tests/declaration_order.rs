//! Shared declaration-order check for fuzz enums.

use std::fmt::Debug;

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
