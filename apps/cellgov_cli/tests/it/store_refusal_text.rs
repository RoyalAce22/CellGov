//! The exact refusal text of the store commands that find no entry, and
//! of the decrypting commands in a build without the `decrypt` feature.

use cellgov_testkit::paths::workspace_root;
use cellgov_testkit::scratch::scratch_labeled;
use std::process::Command;

const EXIT_FAILED: i32 = 1;

/// Run `args` against an empty store and return the exit status and
/// the last stderr line.
fn refusal(label: &str, args: &[&str]) -> (i32, String) {
    let root = scratch_labeled(label);
    let vfs_root = root.join("dev_hdd0");
    std::fs::create_dir_all(&vfs_root).expect("create the VFS root");
    let out = Command::new(env!("CARGO_BIN_EXE_cellgov"))
        .args(args)
        .arg("--vfs-root")
        .arg(&vfs_root)
        .current_dir(workspace_root())
        .output()
        .expect("spawn cellgov");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let last = stderr.lines().last().unwrap_or_default().to_string();
    (
        out.status.code().expect("the process was not signalled"),
        last,
    )
}

#[test]
fn a_firmware_lookup_on_an_empty_store_names_the_version_and_no_install() {
    for command in ["show", "verify"] {
        let (code, line) = refusal("refusal_fw", &["firmware", command, "9.99"]);
        assert_eq!(code, EXIT_FAILED, "firmware {command}: {line}");
        assert_eq!(
            line, "no firmware \"9.99\" is installed; installed: <none>",
            "firmware {command}"
        );
    }
}

#[test]
fn a_title_lookup_on_an_empty_store_names_the_title_and_no_install() {
    for command in ["show", "verify"] {
        let (code, line) = refusal("refusal_title", &["title", command, "NOSUCH000"]);
        assert_eq!(code, EXIT_FAILED, "title {command}: {line}");
        assert_eq!(
            line, "no title \"NOSUCH000\" is installed; installed: <none>",
            "title {command}"
        );
    }
}

#[cfg(not(feature = "decrypt"))]
#[test]
fn each_decrypting_command_without_the_feature_refuses_with_its_own_name() {
    let cases: [(&str, &[&str]); 5] = [
        ("firmware install", &["firmware", "install", "absent.PUP"]),
        ("firmware kernels", &["firmware", "kernels"]),
        ("title install", &["title", "install", "absent.pkg"]),
        (
            "title install-update",
            &["title", "install-update", "absent.pkg"],
        ),
        ("self decrypt", &["self", "decrypt", "absent.self"]),
    ];
    for (name, args) in cases {
        let (code, line) = refusal("refusal_decrypt", args);
        assert_eq!(code, EXIT_FAILED, "{name}: {line}");
        assert_eq!(
            line,
            format!(
                "`{name}` decrypts, and this cellgov was built without the `decrypt` cargo \
                 feature; rebuild with `cargo build -p cellgov_cli --features decrypt`"
            ),
            "{name}"
        );
    }
}
