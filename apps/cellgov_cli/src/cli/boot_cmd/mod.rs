//! What the commands that boot a title resolve first: the composition, the
//! plan and the loaded executable. `boot`, `explore title` and
//! `dev fixture-gen` use them.

mod compose;
mod inputs;

pub(crate) use compose::{
    anchor_plan, firmware_module_dir, plan_max_steps, resolve_composition, try_resolve_composition,
    CompositionResolutionError,
};
pub(crate) use inputs::{resolve_boot_inputs, try_resolve_cell_inputs, BootInputs};

#[cfg(test)]
#[path = "tests/composition_refusal_tests.rs"]
mod composition_refusal_tests;
