//! What the build script learns about a build: its sources, for the head of a
//! boot log, and whether the program may hold the builder's directories.

use std::path::Path;
use std::process::Command;

use cellgov_testkit::scratch::scratch_labeled;

#[allow(
    dead_code,
    clippy::print_stdout,
    reason = "the build script's `main` prints for cargo, and no test runs it"
)]
#[path = "../../build.rs"]
mod build_script;
use build_script::{checkout, trims_paths, SOURCES};

#[test]
fn a_build_trims_its_paths_only_when_cargo_trims_the_program() {
    for (scope, trimmed) in [
        (None, false),
        (Some(""), false),
        (Some("none"), false),
        (Some("diagnostics"), false),
        (Some("object"), true),
        (Some("all"), true),
        (Some("diagnostics,object"), true),
    ] {
        assert_eq!(trims_paths(scope), trimmed, "{scope:?}");
    }
}

/// Runs git in `root` with no configuration of the user, and returns its output.
fn git(root: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        command.env_remove(name);
    }
    let output = command
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", root.join("no-configuration"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(root)
        .output()
        .expect("git runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?}: {stderr}");
    String::from_utf8(output.stdout)
        .expect("UTF-8")
        .trim()
        .to_string()
}

#[test]
fn a_build_names_its_commit_and_its_changed_sources_only_from_its_own_checkout() {
    let root = scratch_labeled("build_checkout");
    let package = root.join("apps/cellgov_cli");
    let write = |path: &str, text: &str| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().expect("a directory")).expect("create it");
        std::fs::write(path, text).expect("write the file");
    };
    write(".config/dist.toml", "one");
    write("apps/cellgov_cli/build.rs", "fn main() {}");
    write("crates/a/src/lib.rs", "one");
    write("docs/guide.md", "one");
    let found = || checkout(&package).map(|found| (found.commit, found.changed));
    let head = || git(&root, &["rev-parse", "--short=9", "HEAD"]);

    assert_eq!(found(), None, "no checkout");

    git(&root, &["init", "--quiet"]);
    git(&root, &["config", "diff.relative", "true"]);
    git(&root, &["add", "docs"]);
    git(&root, &["commit", "--quiet", "-m", "docs"]);
    assert_eq!(found(), None, "a checkout that does not track the package");

    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "-m", "sources"]);
    let first = head();
    assert_eq!(found(), Some((first.clone(), Some(false))), "clean");

    write("docs/guide.md", "two");
    write("crates/a/notes.txt", "a file that git does not track");
    assert_eq!(found(), Some((first.clone(), Some(false))), "no source");

    write("crates/a/src/lib.rs", "one and two");
    assert_eq!(found(), Some((first.clone(), Some(true))), "a source");
    git(&root, &["add", "crates/a/src"]);
    assert_eq!(
        found(),
        Some((first.clone(), Some(true))),
        "a staged source"
    );
    write("crates/a/src/lib.rs", "one");
    assert_eq!(found(), Some((first.clone(), Some(false))), "only staged");
    write("crates/a/src/lib.rs", "one and two");

    git(&root, &["commit", "--quiet", "-m", "source"]);
    let second = head();
    assert_ne!(first, second);
    assert_eq!(found(), Some((second.clone(), Some(false))), "clean again");

    write(".config/dist.toml", "two");
    assert_eq!(
        found(),
        Some((second, Some(true))),
        "the profile of a program to give away"
    );
}

#[test]
fn each_source_path_of_the_build_script_exists() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Cargo runs a build script at each build if a path that it names is gone.
    let gone: Vec<&str> = SOURCES
        .into_iter()
        .filter(|path| !package.join(path).exists())
        .collect();
    assert_eq!(gone, Vec::<&str>::new());
}
