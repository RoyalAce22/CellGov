use super::*;

#[test]
fn a_child_interrupt_remains_a_command_error() {
    let error = separate_spawn_command_error(game::SpawnError::Command(CommandError::Interrupted))
        .expect_err("a child interrupt reaches the process boundary");
    assert!(matches!(error, CommandError::Interrupted));
}
