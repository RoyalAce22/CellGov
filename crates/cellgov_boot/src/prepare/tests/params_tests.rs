//! Process-parameter decode rules: step budget, priority, stack.

mod step_call_cap_tests {
    use super::super::step_call_cap;

    /// `(case, max_instructions, budget, (step calls, effective cap))`.
    const CASES: &[(&str, usize, usize, (usize, usize))] = &[
        // The boot bench default: 100M instructions at the
        // architectural 256-instruction step grant.
        (
            "an exact multiple reaches every requested instruction",
            100_000_000,
            256,
            (390_625, 100_000_000),
        ),
        ("one whole grant is one step call", 256, 256, (1, 256)),
        // The boot run default: 100_000 is not a multiple of 256, so
        // 160 requested instructions can never be retired.
        (
            "a remainder is unreachable and shows in the effective cap",
            100_000,
            256,
            (390, 99_840),
        ),
        (
            "just under two grants still buys only one",
            511,
            256,
            (1, 256),
        ),
        (
            "a budget of one passes the instruction cap through",
            7,
            1,
            (7, 7),
        ),
        ("a budget of one passes a zero cap through", 0, 1, (0, 0)),
    ];

    #[test]
    fn step_call_cap_retires_only_whole_step_grants() {
        assert_eq!(CASES.len(), 6);
        for &(case, max_instructions, budget, want) in CASES {
            assert_eq!(
                step_call_cap(max_instructions, budget),
                want,
                "{case}: step_call_cap({max_instructions}, {budget})"
            );
        }
    }
}

mod primary_prio_tests {
    use super::super::{resolve_primary_prio, DEFAULT_PRIMARY_PRIO};
    use crate::NullSink;

    #[test]
    fn an_absent_param_segment_takes_the_kernel_default() {
        assert_eq!(resolve_primary_prio(None, &NullSink), DEFAULT_PRIMARY_PRIO);
    }

    #[test]
    fn a_declaration_inside_the_accepted_range_is_adopted() {
        for p in [0, 1, 100, 1001, 3070, 3071] {
            assert_eq!(resolve_primary_prio(Some(p), &NullSink), p as u32);
        }
    }

    #[test]
    fn a_declaration_at_or_above_the_ceiling_falls_back_to_the_default() {
        for p in [3072, 3073, 100_000, i32::MAX] {
            assert_eq!(
                resolve_primary_prio(Some(p), &NullSink),
                DEFAULT_PRIMARY_PRIO
            );
        }
    }

    #[test]
    fn a_negative_declaration_falls_back_instead_of_wrapping() {
        for p in [-1, -512, -513, i32::MIN] {
            assert_eq!(
                resolve_primary_prio(Some(p), &NullSink),
                DEFAULT_PRIMARY_PRIO
            );
        }
    }
}

mod primary_entry_sp_tests {
    use super::super::primary_entry_sp;
    use cellgov_ps3_abi::hw::address_space::{
        PS3_ABI_MIN_STACK_FRAME as ENTRY_FRAME_RESERVE, PS3_CHILD_STACKS_BASE,
        PS3_PRIMARY_STACK_BASE, PS3_PRIMARY_STACK_SIZE, PS3_PRIMARY_STACK_SIZE_MAX,
        PS3_PRIMARY_STACK_SIZE_MIN,
    };

    #[test]
    fn the_entry_frame_stays_below_the_child_stack_arena() {
        // The lowest child-thread stack block starts at
        // PS3_CHILD_STACKS_BASE, so a callee's LR/CR/parameter-save
        // stores above the entry r1 must all land under it, even for the
        // largest stack.
        let sp = primary_entry_sp(PS3_PRIMARY_STACK_SIZE_MAX);
        assert!(
            sp + ENTRY_FRAME_RESERVE <= PS3_CHILD_STACKS_BASE,
            "entry frame 0x{sp:x}+0x{ENTRY_FRAME_RESERVE:x} reaches the child-stack arena",
        );
        assert!(
            sp + ENTRY_FRAME_RESERVE <= PS3_PRIMARY_STACK_BASE + PS3_PRIMARY_STACK_SIZE as u64,
            "entry frame escapes the primary stack reservation",
        );
    }

    #[test]
    fn the_entry_sp_is_quadword_aligned() {
        for size in [
            PS3_PRIMARY_STACK_SIZE_MIN,
            0x1_0000,
            PS3_PRIMARY_STACK_SIZE_MAX,
        ] {
            assert_eq!(primary_entry_sp(size) % 0x10, 0, "size 0x{size:x}");
        }
    }
}

mod primary_stacksize_tests {
    use super::super::{decode_primary_stacksize, primary_entry_sp, resolve_primary_stacksize};
    use crate::NullSink;
    use cellgov_ps3_abi::hw::address_space::{
        PS3_ABI_MIN_STACK_FRAME as ENTRY_FRAME_RESERVE, PS3_PRIMARY_STACK_BASE,
        PS3_PRIMARY_STACK_SIZE, PS3_PRIMARY_STACK_SIZE_DEFAULT, PS3_PRIMARY_STACK_START,
    };

    #[test]
    fn a_count_inside_the_window_is_adopted_and_rounded_up_to_a_page() {
        assert_eq!(decode_primary_stacksize(0x1000), Some(0x1000));
        assert_eq!(decode_primary_stacksize(0x1001), Some(0x2000));
        assert_eq!(decode_primary_stacksize(0xF_FFFF), Some(0x10_0000));
        assert_eq!(decode_primary_stacksize(0x10_0000), Some(0x10_0000));
    }

    #[test]
    fn a_count_outside_the_window_is_not_adopted() {
        for declared in [0, 0x10, 0x70, 0xFFF, 0x10_0001, u32::MAX] {
            assert_eq!(decode_primary_stacksize(declared), None, "0x{declared:x}");
        }
    }

    #[test]
    fn a_count_the_kernel_does_not_adopt_leaves_the_default() {
        assert_eq!(
            resolve_primary_stacksize(Some(0x10_0001), &NullSink),
            PS3_PRIMARY_STACK_SIZE_DEFAULT
        );
        assert_eq!(
            resolve_primary_stacksize(None, &NullSink),
            PS3_PRIMARY_STACK_SIZE_DEFAULT
        );
    }

    #[test]
    fn the_recorded_stack_range_always_contains_the_whole_entry_frame() {
        for declared in [0u32, 0x9000, 0x10, 0x40, 0x70, 0x40000, 0x100000, u32::MAX] {
            let size = resolve_primary_stacksize(Some(declared), &NullSink);
            let base = PS3_PRIMARY_STACK_START;
            let end = base + u64::from(size);
            let sp = primary_entry_sp(size);
            assert!(
                (base..end).contains(&sp),
                "declared 0x{declared:x} -> stack 0x{base:x}..0x{end:x} excludes SP 0x{sp:x}",
            );
            assert!(
                sp + ENTRY_FRAME_RESERVE <= end,
                "declared 0x{declared:x} -> the entry frame above SP 0x{sp:x} runs past the \
                 stack end 0x{end:x}",
            );
            assert!(
                base >= PS3_PRIMARY_STACK_BASE,
                "declared 0x{declared:x} -> base 0x{base:x} escapes the reservation",
            );
            assert!(
                end <= PS3_PRIMARY_STACK_BASE + PS3_PRIMARY_STACK_SIZE as u64,
                "declared 0x{declared:x} -> end 0x{end:x} escapes the reservation",
            );
        }
    }
}
