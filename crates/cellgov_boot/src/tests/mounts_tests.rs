//! Mount-entry host-path validation, resolution, and registration.

use super::*;

struct TmpDir(cellgov_testkit::scratch::ScratchDir);
impl TmpDir {
    fn new(name: &str) -> Self {
        Self(cellgov_testkit::scratch::scratch_labeled(name))
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

fn entry(prefix: &str, host: &str, override_env: Option<&str>) -> MountEntry {
    MountEntry {
        prefix: prefix.to_string(),
        host: Some(host.to_string()),
        override_env: override_env.map(|s| s.to_string()),
    }
}

fn hostless_entry(prefix: &str, override_env: Option<&str>) -> MountEntry {
    MountEntry {
        prefix: prefix.to_string(),
        host: None,
        override_env: override_env.map(|s| s.to_string()),
    }
}

/// Canonicalize on both sides so the `\\?\` prefix Windows adds
/// does not break portable assertions.
fn canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).expect("canonicalize")
}

fn mount_roots(host: &Lv2Host) -> Vec<PathBuf> {
    host.fs_mounts()
        .mounts()
        .next()
        .expect("one mount")
        .roots()
        .to_vec()
}

/// The prefix every [`OVERRIDES`] row registers.
const PREFIX: &str = "/app_home";

const EMPTY_PREFIX: &str = "prefix is empty";
const UNROOTED_PREFIX: &str = "prefix must start with '/'";
const DOTDOT_PREFIX: &str = "prefix must not contain '..' segments";
const EMPTY_HOST: &str = "host string is empty";
const BACKSLASH: &str =
    "host must not contain '\\' (backslash); use POSIX-shape forward slashes only";
const DOTDOT_HOST: &str = "host must not contain '..' segments";
const NON_POSIX: &str = "host must use POSIX shape; rewrite with forward slashes and a leading \
                         '/' for an absolute path";
const EMPTY_ENV_NAME: &str =
    "override_env name is empty; either remove the field or set it to a real env-var name";

/// Make `make_dirs` and `make_files` under `workspace`, then register
/// the one entry `(prefix, host, env_name)` with a getter that answers
/// `env_value` for `env_name` and `None` for every other name. A
/// success returns the roots the host table holds for the entry.
fn register_one(
    workspace: &Path,
    prefix: &str,
    host: &str,
    env_name: Option<&str>,
    env_value: Option<&str>,
    make_dirs: &[&str],
    make_files: &[&str],
) -> Result<Vec<PathBuf>, MountRegisterError> {
    for dir in make_dirs {
        std::fs::create_dir_all(workspace.join(dir)).unwrap();
    }
    for file in make_files {
        std::fs::write(workspace.join(file), b"x").unwrap();
    }
    let getter = |name: &str| match env_name {
        Some(wanted) if wanted == name => env_value.map(str::to_string),
        _ => None,
    };
    let mut lv2 = Lv2Host::new();
    let n = register_mounts(
        &[entry(prefix, host, env_name)],
        workspace,
        &[],
        getter,
        &mut lv2,
    )?;
    assert_eq!(n, 1, "one entry registers one mount");
    Ok(mount_roots(&lv2))
}

/// What registering one [`OVERRIDES`] row yields.
#[derive(Debug)]
enum Want {
    /// Success, with these roots relative to the workspace.
    Roots(&'static [&'static str]),
    /// [`MountRegisterError::HostRootMissing`] naming this override
    /// env var, or none.
    Missing(Option<&'static str>),
    /// [`MountRegisterError::HostRootNotDirectory`].
    NotDirectory,
    /// [`MountRegisterError::HostRootIo`] with a non-empty source.
    Io,
    /// [`MountRegisterError::InvalidHost`] with exactly this reason.
    InvalidHost(&'static str),
}

/// One entry at [`PREFIX`]: its host, its override env var, the getter
/// value for that var, what exists under the workspace, and the result.
/// The rows with no env var are the manifest-host baseline an override
/// replaces.
struct Override {
    case: &'static str,
    host: &'static str,
    env_name: Option<&'static str>,
    env_value: Option<&'static str>,
    make_dirs: &'static [&'static str],
    make_files: &'static [&'static str],
    want: Want,
}

const OVERRIDES: &[Override] = &[
    Override {
        case: "relative host resolves under the workspace",
        host: "assets",
        env_name: None,
        env_value: None,
        make_dirs: &["assets"],
        make_files: &[],
        want: Want::Roots(&["assets"]),
    },
    Override {
        case: "missing host root names no env var",
        host: "does/not/exist",
        env_name: None,
        env_value: None,
        make_dirs: &[],
        make_files: &[],
        want: Want::Missing(None),
    },
    Override {
        case: "host root that is a file",
        host: "not_a_dir",
        env_name: None,
        env_value: None,
        make_dirs: &[],
        make_files: &["not_a_dir"],
        want: Want::NotDirectory,
    },
    Override {
        // NUL passes shape validation but metadata() rejects it with
        // InvalidInput, which reaches the HostRootIo arm portably.
        case: "NUL byte in the host",
        host: "foo\0bar",
        env_name: None,
        env_value: None,
        make_dirs: &[],
        make_files: &[],
        want: Want::Io,
    },
    Override {
        case: "override value replaces the manifest host",
        host: "manifest_dir",
        env_name: Some("CELLGOV_TEST_OVERRIDE"),
        env_value: Some("real_dir"),
        make_dirs: &["manifest_dir", "real_dir"],
        make_files: &[],
        want: Want::Roots(&["real_dir"]),
    },
    Override {
        case: "empty override value falls through to the manifest host",
        host: "fallback",
        env_name: Some("CELLGOV_EMPTY_OVERRIDE"),
        env_value: Some(""),
        make_dirs: &["fallback"],
        make_files: &[],
        want: Want::Roots(&["fallback"]),
    },
    Override {
        case: "whitespace-only override value falls through to the manifest host",
        host: "fallback",
        env_name: Some("CELLGOV_WS_OVERRIDE"),
        env_value: Some(" \n\t "),
        make_dirs: &["fallback"],
        make_files: &[],
        want: Want::Roots(&["fallback"]),
    },
    Override {
        case: "override value naming a missing dir carries the env var",
        host: "manifest_dir",
        env_name: Some("CELLGOV_MISSING_OVERRIDE"),
        env_value: Some("nope/does/not/exist"),
        make_dirs: &["manifest_dir"],
        make_files: &[],
        want: Want::Missing(Some("CELLGOV_MISSING_OVERRIDE")),
    },
    Override {
        case: "override value obeys the host shape rules",
        host: "manifest_dir",
        env_name: Some("CELLGOV_BAD_OVERRIDE"),
        env_value: Some("../escape"),
        make_dirs: &["manifest_dir"],
        make_files: &[],
        want: Want::InvalidHost(DOTDOT_HOST),
    },
    Override {
        case: "empty override env name",
        host: "manifest_dir",
        env_name: Some(""),
        env_value: None,
        make_dirs: &["manifest_dir"],
        make_files: &[],
        want: Want::InvalidHost(EMPTY_ENV_NAME),
    },
];

#[test]
fn one_entry_registers_or_refuses_as_each_override_row_says() {
    assert_eq!(OVERRIDES.len(), 10);
    for (i, row) in OVERRIDES.iter().enumerate() {
        let workspace = TmpDir::new(&format!("override_row_{i}"));
        let inputs = format!(
            "case {:?}: host {:?}, env {:?} = {:?}, dirs {:?}, files {:?}",
            row.case, row.host, row.env_name, row.env_value, row.make_dirs, row.make_files,
        );
        let got = register_one(
            workspace.path(),
            PREFIX,
            row.host,
            row.env_name,
            row.env_value,
            row.make_dirs,
            row.make_files,
        );
        match (&row.want, got) {
            (Want::Roots(dirs), Ok(roots)) => {
                let expected: Vec<PathBuf> = dirs
                    .iter()
                    .map(|dir| canon(&workspace.path().join(dir)))
                    .collect();
                assert_eq!(roots, expected, "{inputs}");
            }
            (
                Want::Missing(env),
                Err(MountRegisterError::HostRootMissing {
                    prefix,
                    override_env,
                    ..
                }),
            ) => {
                assert_eq!(prefix, PREFIX, "{inputs}");
                assert_eq!(override_env.as_deref(), *env, "{inputs}");
            }
            (Want::NotDirectory, Err(MountRegisterError::HostRootNotDirectory { prefix, .. })) => {
                assert_eq!(prefix, PREFIX, "{inputs}");
            }
            (Want::Io, Err(MountRegisterError::HostRootIo { prefix, source, .. })) => {
                assert_eq!(prefix, PREFIX, "{inputs}");
                assert!(!source.to_string().is_empty(), "{inputs}");
            }
            (
                Want::InvalidHost(want),
                Err(MountRegisterError::InvalidHost { prefix, reason, .. }),
            ) => {
                assert_eq!(prefix, PREFIX, "{inputs}");
                assert_eq!(reason, *want, "{inputs}");
            }
            (want, got) => panic!("{inputs}: expected {want:?}, got {got:?}"),
        }
    }
}

/// The rule a [`SHAPES`] row breaks, or that it breaks none.
#[derive(Debug)]
enum Shape {
    /// `register_mounts` refuses the prefix with exactly this reason.
    Prefix(&'static str),
    /// `validate_host_shape` and `register_mounts` both refuse the host
    /// with exactly this reason.
    Host(&'static str),
    /// `validate_host_shape` accepts the host.
    Accepted,
}

/// `(case, prefix, host, rule)`. Every refused row names a host the
/// workspace does not hold, so a refusal comes before any I/O.
const SHAPES: &[(&str, &str, &str, Shape)] = &[
    (
        "empty prefix",
        "",
        "missing/dir",
        Shape::Prefix(EMPTY_PREFIX),
    ),
    (
        "unrooted prefix",
        "app_home",
        "missing/dir",
        Shape::Prefix(UNROOTED_PREFIX),
    ),
    (
        "dotdot segment in the prefix",
        "/app_home/../etc",
        "missing/dir",
        Shape::Prefix(DOTDOT_PREFIX),
    ),
    (
        "invalid prefix takes precedence over a missing host",
        "not_rooted",
        "path/does/not/exist",
        Shape::Prefix(UNROOTED_PREFIX),
    ),
    ("empty host", PREFIX, "", Shape::Host(EMPTY_HOST)),
    (
        "leading dotdot",
        PREFIX,
        "../escape",
        Shape::Host(DOTDOT_HOST),
    ),
    (
        "leading dotdot, short",
        PREFIX,
        "../foo",
        Shape::Host(DOTDOT_HOST),
    ),
    (
        "dotdot mid-path",
        PREFIX,
        "assets/../escape",
        Shape::Host(DOTDOT_HOST),
    ),
    (
        "dotdot under an absolute path",
        PREFIX,
        "/abs/../escape",
        Shape::Host(DOTDOT_HOST),
    ),
    (
        "windows path with a drive letter",
        PREFIX,
        "C:\\Users\\me\\flow",
        Shape::Host(BACKSLASH),
    ),
    (
        "drive letter, backslash",
        PREFIX,
        "C:\\foo",
        Shape::Host(BACKSLASH),
    ),
    (
        "drive letter, forward slash",
        PREFIX,
        "C:/foo",
        Shape::Host(NON_POSIX),
    ),
    ("bare drive letter", PREFIX, "C:", Shape::Host(NON_POSIX)),
    (
        "other drive letter, backslashes",
        PREFIX,
        "Z:\\Users\\me",
        Shape::Host(BACKSLASH),
    ),
    (
        "unc share",
        PREFIX,
        "\\\\server\\share",
        Shape::Host(BACKSLASH),
    ),
    ("backslash root", PREFIX, "\\foo", Shape::Host(BACKSLASH)),
    (
        "backslash dotdot mid-string",
        PREFIX,
        "foo\\..\\bar",
        Shape::Host(BACKSLASH),
    ),
    (
        "backslash separator",
        PREFIX,
        "assets\\sub",
        Shape::Host(BACKSLASH),
    ),
    (
        "backslash after a forward slash",
        PREFIX,
        "a/b\\c",
        Shape::Host(BACKSLASH),
    ),
    (
        "relative posix path",
        PREFIX,
        "tests/fixtures/foo",
        Shape::Accepted,
    ),
    ("absolute posix path", PREFIX, "/abs/path", Shape::Accepted),
    (
        "dot-relative posix path",
        PREFIX,
        "./relative",
        Shape::Accepted,
    ),
];

#[test]
fn each_prefix_and_host_shape_is_refused_by_its_rule_or_accepted() {
    assert_eq!(SHAPES.len(), 22);
    let workspace = TmpDir::new("shape_rows");
    for (case, prefix, host, shape) in SHAPES {
        let inputs = format!("case {case:?}: prefix {prefix:?}, host {host:?}");
        match shape {
            Shape::Prefix(want) => {
                match register_one(workspace.path(), prefix, host, None, None, &[], &[]) {
                    Err(MountRegisterError::InvalidPrefix {
                        prefix: got_prefix,
                        reason,
                    }) => {
                        assert_eq!(got_prefix, *prefix, "{inputs}");
                        assert_eq!(reason, *want, "{inputs}");
                    }
                    other => panic!("{inputs}: expected InvalidPrefix, got {other:?}"),
                }
            }
            Shape::Host(want) => {
                let validated = validate_host_shape(prefix, host);
                let registered =
                    register_one(workspace.path(), prefix, host, None, None, &[], &[]).map(drop);
                for (path, got) in [("validate", validated), ("register", registered)] {
                    match got {
                        Err(MountRegisterError::InvalidHost {
                            prefix: got_prefix,
                            host: got_host,
                            reason,
                        }) => {
                            assert_eq!(got_prefix, *prefix, "{inputs} via {path}");
                            assert_eq!(got_host, *host, "{inputs} via {path}");
                            assert_eq!(reason, *want, "{inputs} via {path}");
                        }
                        other => panic!("{inputs} via {path}: expected InvalidHost, got {other:?}"),
                    }
                }
            }
            Shape::Accepted => {
                let got = validate_host_shape(prefix, host);
                assert!(got.is_ok(), "{inputs}: expected accepted, got {got:?}");
            }
        }
    }
}

#[test]
fn register_zero_entries_succeeds_with_count_zero() {
    let mut host = Lv2Host::new();
    let baseline = host.fs_mounts().mounts().count();
    let n = register_mounts(&[], Path::new("/unused"), &[], |_| None, &mut host).unwrap();
    assert_eq!(n, 0);
    assert_eq!(host.fs_mounts().mounts().count(), baseline);
}

#[test]
fn registration_order_matches_manifest_order() {
    let workspace = TmpDir::new("order");
    std::fs::create_dir_all(workspace.path().join("app_home")).unwrap();
    std::fs::create_dir_all(workspace.path().join("dev_hdd0")).unwrap();
    let mut host = Lv2Host::new();
    let entries = vec![
        entry("/dev_hdd0", "dev_hdd0", None),
        entry("/app_home", "app_home", None),
    ];
    register_mounts(&entries, workspace.path(), &[], |_| None, &mut host).unwrap();
    let prefixes: Vec<&str> = host
        .fs_mounts()
        .mounts()
        .map(|m| m.prefix.as_str())
        .collect();
    assert_eq!(prefixes, vec!["/dev_hdd0", "/app_home"]);
}

#[test]
fn first_failure_leaves_host_mount_table_untouched() {
    let workspace = TmpDir::new("atomicity");
    std::fs::create_dir_all(workspace.path().join("ok_dir")).unwrap();
    let mut host = Lv2Host::new();
    let baseline = host.fs_mounts().mounts().count();
    let entries = vec![
        entry("/ok", "ok_dir", None),
        entry("/missing", "does_not_exist", None),
    ];
    let _err = register_mounts(&entries, workspace.path(), &[], |_| None, &mut host)
        .expect_err("entry 1 must fail");
    assert_eq!(
        host.fs_mounts().mounts().count(),
        baseline,
        "host mount table must be untouched after first-failure",
    );
}

#[test]
fn in_slice_duplicate_prefix_is_rejected() {
    let workspace = TmpDir::new("slice_dup");
    std::fs::create_dir_all(workspace.path().join("a")).unwrap();
    std::fs::create_dir_all(workspace.path().join("b")).unwrap();
    let mut host = Lv2Host::new();
    let entries = vec![entry("/app_home", "a", None), entry("/app_home", "b", None)];
    let err = register_mounts(&entries, workspace.path(), &[], |_| None, &mut host)
        .expect_err("in-slice duplicate must surface");
    assert!(matches!(err, MountRegisterError::DuplicatePrefix { .. }));
    assert_eq!(host.fs_mounts().mounts().count(), 0);
}

#[test]
fn trailing_slash_prefix_dedup_matches_fsmount_normalization() {
    // FsMount::new strips trailing `/`, so `/app_home` and
    // `/app_home/` collide after normalization.
    let workspace = TmpDir::new("trailing_slash");
    std::fs::create_dir_all(workspace.path().join("a")).unwrap();
    std::fs::create_dir_all(workspace.path().join("b")).unwrap();
    let mut host = Lv2Host::new();
    let entries = vec![
        entry("/app_home", "a", None),
        entry("/app_home/", "b", None),
    ];
    let err = register_mounts(&entries, workspace.path(), &[], |_| None, &mut host)
        .expect_err("trailing-slash collision must surface");
    assert!(matches!(err, MountRegisterError::DuplicatePrefix { .. }));
}

#[test]
fn cross_call_duplicate_prefix_is_rejected() {
    let workspace = TmpDir::new("cross_call");
    std::fs::create_dir_all(workspace.path().join("a")).unwrap();
    std::fs::create_dir_all(workspace.path().join("b")).unwrap();
    let mut host = Lv2Host::new();
    register_mounts(
        &[entry("/app_home", "a", None)],
        workspace.path(),
        &[],
        |_| None,
        &mut host,
    )
    .unwrap();
    let err = register_mounts(
        &[entry("/app_home", "b", None)],
        workspace.path(),
        &[],
        |_| None,
        &mut host,
    )
    .expect_err("cross-call duplicate must surface");
    assert!(matches!(err, MountRegisterError::DuplicatePrefix { .. }));
    assert_eq!(host.fs_mounts().mounts().count(), 1);
}

#[test]
fn disjoint_register_mounts_calls_compose() {
    let workspace = TmpDir::new("disjoint");
    std::fs::create_dir_all(workspace.path().join("a")).unwrap();
    std::fs::create_dir_all(workspace.path().join("b")).unwrap();
    let mut host = Lv2Host::new();
    register_mounts(
        &[entry("/app_home", "a", None)],
        workspace.path(),
        &[],
        |_| None,
        &mut host,
    )
    .unwrap();
    register_mounts(
        &[entry("/dev_hdd0", "b", None)],
        workspace.path(),
        &[],
        |_| None,
        &mut host,
    )
    .unwrap();
    assert_eq!(host.fs_mounts().mounts().count(), 2);
}

#[test]
fn absent_host_defaults_to_the_eboot_directory() {
    let workspace = TmpDir::new("hostless_workspace");
    let usrdir = TmpDir::new("hostless_usrdir");
    let mut host = Lv2Host::new();
    let entries = vec![hostless_entry("/app_home", Some("CELLGOV_HOSTLESS_UNSET"))];
    let n = register_mounts(
        &entries,
        workspace.path(),
        &[usrdir.path().to_path_buf()],
        |_| None,
        &mut host,
    )
    .unwrap();
    assert_eq!(n, 1);
    assert_eq!(mount_roots(&host), vec![canon(usrdir.path())]);
}

#[test]
fn override_env_replaces_the_default_eboot_directory() {
    let workspace = TmpDir::new("hostless_override_workspace");
    let usrdir = TmpDir::new("hostless_override_usrdir");
    std::fs::create_dir_all(workspace.path().join("real_dir")).unwrap();
    let mut host = Lv2Host::new();
    let entries = vec![hostless_entry("/app_home", Some("CELLGOV_HOSTLESS_SET"))];
    let getter = |name: &str| {
        if name == "CELLGOV_HOSTLESS_SET" {
            Some("real_dir".to_string())
        } else {
            None
        }
    };
    register_mounts(
        &entries,
        workspace.path(),
        &[usrdir.path().to_path_buf()],
        getter,
        &mut host,
    )
    .unwrap();
    assert_eq!(
        mount_roots(&host),
        vec![canon(&workspace.path().join("real_dir"))]
    );
}

#[test]
fn absent_host_and_no_eboot_directory_is_a_no_host_error() {
    let workspace = TmpDir::new("hostless_nowhere");
    let mut host = Lv2Host::new();
    let entries = vec![hostless_entry(
        "/app_home",
        Some("CELLGOV_HOSTLESS_NOWHERE"),
    )];
    let err = register_mounts(&entries, workspace.path(), &[], |_| None, &mut host)
        .expect_err("no host anywhere must surface");
    let msg = err.to_string();
    match err {
        MountRegisterError::NoHost {
            prefix,
            override_env,
        } => {
            assert_eq!(prefix, "/app_home");
            assert_eq!(override_env.as_deref(), Some("CELLGOV_HOSTLESS_NOWHERE"));
        }
        other => panic!("expected NoHost, got {other}"),
    }
    assert!(
        msg.contains("CELLGOV_HOSTLESS_NOWHERE is unset"),
        "Display names the env var the developer can set, got: {msg}",
    );
    assert_eq!(host.fs_mounts().mounts().count(), 0);
}

#[test]
fn declared_host_wins_over_the_eboot_directory() {
    let workspace = TmpDir::new("declared_vs_usrdir");
    let usrdir = TmpDir::new("declared_vs_usrdir_usrdir");
    std::fs::create_dir_all(workspace.path().join("declared")).unwrap();
    let mut host = Lv2Host::new();
    let entries = vec![entry("/app_home", "declared", None)];
    register_mounts(
        &entries,
        workspace.path(),
        &[usrdir.path().to_path_buf()],
        |_| None,
        &mut host,
    )
    .unwrap();
    assert_eq!(
        mount_roots(&host),
        vec![canon(&workspace.path().join("declared"))]
    );
}

#[test]
fn override_env_alone_suffices_without_an_eboot_directory() {
    let workspace = TmpDir::new("hostless_env_only");
    std::fs::create_dir_all(workspace.path().join("real_dir")).unwrap();
    let mut host = Lv2Host::new();
    let entries = vec![hostless_entry(
        "/app_home",
        Some("CELLGOV_HOSTLESS_ENV_ONLY"),
    )];
    let getter = |name: &str| {
        if name == "CELLGOV_HOSTLESS_ENV_ONLY" {
            Some("real_dir".to_string())
        } else {
            None
        }
    };
    register_mounts(&entries, workspace.path(), &[], getter, &mut host).unwrap();
    assert_eq!(
        mount_roots(&host),
        vec![canon(&workspace.path().join("real_dir"))]
    );
}

#[test]
fn whitespace_only_override_env_falls_through_to_the_eboot_directory() {
    let workspace = TmpDir::new("hostless_ws_workspace");
    let usrdir = TmpDir::new("hostless_ws_usrdir");
    let mut host = Lv2Host::new();
    let entries = vec![hostless_entry("/app_home", Some("CELLGOV_HOSTLESS_WS"))];
    let getter = |name: &str| {
        if name == "CELLGOV_HOSTLESS_WS" {
            Some("   ".to_string())
        } else {
            None
        }
    };
    register_mounts(
        &entries,
        workspace.path(),
        &[usrdir.path().to_path_buf()],
        getter,
        &mut host,
    )
    .unwrap();
    assert_eq!(mount_roots(&host), vec![canon(usrdir.path())]);
}

#[test]
fn an_empty_declared_host_does_not_fall_through_to_the_eboot_directory() {
    let workspace = TmpDir::new("empty_host_vs_usrdir");
    let usrdir = TmpDir::new("empty_host_vs_usrdir_usrdir");
    let mut host = Lv2Host::new();
    let entries = vec![entry("/app_home", "", None)];
    let err = register_mounts(
        &entries,
        workspace.path(),
        &[usrdir.path().to_path_buf()],
        |_| None,
        &mut host,
    )
    .expect_err("an empty host is a shape error, not an omitted one");
    assert!(
        matches!(err, MountRegisterError::InvalidHost { .. }),
        "expected InvalidHost, got {err:?}",
    );
    assert_eq!(host.fs_mounts().mounts().count(), 0);
}

#[test]
fn absent_host_without_an_override_env_names_that_in_the_error() {
    let workspace = TmpDir::new("hostless_no_env_nowhere");
    let mut host = Lv2Host::new();
    let entries = vec![hostless_entry("/app_home", None)];
    let err = register_mounts(&entries, workspace.path(), &[], |_| None, &mut host)
        .expect_err("no host anywhere must surface");
    let msg = err.to_string();
    match err {
        MountRegisterError::NoHost {
            prefix,
            override_env,
        } => {
            assert_eq!(prefix, "/app_home");
            assert!(override_env.is_none());
        }
        other => panic!("expected NoHost, got {other}"),
    }
    assert!(
        msg.contains("names no override_env"),
        "Display says there is no env var to set, got: {msg}",
    );
}

#[test]
fn an_empty_eboot_directory_counts_as_absent() {
    let workspace = TmpDir::new("hostless_empty_usrdir");
    let mut host = Lv2Host::new();
    let entries = vec![hostless_entry("/app_home", Some("CELLGOV_HOSTLESS_EMPTY"))];
    let err = register_mounts(
        &entries,
        workspace.path(),
        &[PathBuf::new()],
        |_| None,
        &mut host,
    )
    .expect_err("an empty EBOOT directory is no directory");
    assert!(
        matches!(err, MountRegisterError::NoHost { .. }),
        "expected NoHost rather than a probe of \"\", got {err:?}",
    );
    assert_eq!(host.fs_mounts().mounts().count(), 0);
}
