use super::*;

#[test]
fn context_from_env_takes_the_root_and_invocation_it_is_given() {
    let root = PathBuf::from("some-root");
    let context = Context::from_env(root.clone(), "runner_ps3");
    assert_eq!(context.workspace_root, root);
    assert_eq!(context.invocation, "runner_ps3");
    assert_eq!(context.marker_dir, load::default_marker_dir());
    assert_eq!(context.queue, Queue::host_wide());
    assert!(!context.command_line.is_empty());
}

#[test]
fn context_reads_the_host_profile_and_holder_each_from_its_own_variable() {
    let var = |name: &str| match name {
        crate::env::HOST => Some("host-value".to_string()),
        crate::env::PROFILE => Some("profile-value".to_string()),
        "USERNAME" => Some("someone".to_string()),
        "COMPUTERNAME" => Some("somewhere".to_string()),
        _ => None,
    };
    let command_line = vec!["runner_ps3".to_string(), "status".to_string()];
    let context = Context::from_vars(
        PathBuf::from("some-root"),
        "runner_ps3",
        var,
        command_line.clone(),
    );
    assert_eq!(context.host_env.as_deref(), Some("host-value"));
    assert_eq!(context.profile_env.as_deref(), Some("profile-value"));
    assert_eq!(context.who, "someone@somewhere");
    assert_eq!(context.command_line, command_line);
}

#[test]
fn env_var_reads_a_set_variable_and_an_unset_one_as_none() {
    assert_eq!(
        env_var("CARGO_PKG_NAME").as_deref(),
        Some(env!("CARGO_PKG_NAME"))
    );
    assert_eq!(env_var("CELLGOV_RUNNER_PS3_NO_SUCH_VARIABLE"), None);
}
