use super::CompositionResolutionError;
use crate::cli::exit::CommandError;
use crate::composition::ComposeError;

#[test]
fn an_environment_refusal_keeps_its_own_diagnostic_context() {
    let error = CompositionResolutionError::Command(CommandError::failed("environment"))
        .into_boot_command_error();
    assert_eq!(error.to_string(), "environment");
}

#[test]
fn a_composition_refusal_keeps_the_boot_context() {
    let error = CompositionResolutionError::Compose(ComposeError::FirmwareDirectory {
        path: "missing".to_string(),
    })
    .into_boot_command_error();
    assert_eq!(
        error.to_string(),
        "boot: --firmware-dir: missing is not an existing directory"
    );
}
