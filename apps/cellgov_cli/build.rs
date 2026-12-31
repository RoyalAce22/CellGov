//! Gives a release build of the CLI its source commit, and whether its sources
//! differ from that commit, for the head of a boot log. A debug build names
//! neither, so that a commit does not build the debug test binaries again. In
//! each build that trims the builder's paths, it sets `trimmed_paths`.

use std::path::Path;
use std::process::Command;

/// The files and directories that the program is built from, relative to this
/// package.
pub(crate) const SOURCES: [&str; 8] = [
    "../../.config/dist.toml",
    "../../apps",
    "../../bridges",
    "../../crates",
    "../../docs/reference/lv2/tables",
    "../../Cargo.toml",
    "../../Cargo.lock",
    "../../rust-toolchain.toml",
];

/// The checkout that holds the sources.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Checkout {
    pub(crate) commit: String,
    /// Whether a tracked file of [`SOURCES`] differs from the commit, or `None`
    /// if git does not tell.
    pub(crate) changed: Option<bool>,
    /// Git adds a line to this file at each commit and each checkout.
    pub(crate) log: String,
}

/// The output of git in `package`, or `None` if git fails.
fn git(package: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    command.arg("--no-optional-locks").args(args);
    // Git gives these to a hook, for the checkout of the hook. Their paths can
    // be relative to the root of that checkout.
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        command.env_remove(name);
    }
    let output = command.current_dir(package).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_string())
}

/// The checkout of the package in the directory `package`, or `None` if git
/// does not track the package.
pub(crate) fn checkout(package: &Path) -> Option<Checkout> {
    // A copy of the sources with no checkout can lie inside another one.
    git(package, &["ls-files", "--error-unmatch", "build.rs"])?;
    // The compiler reads the files themselves, so what the index holds of a
    // tracked file does not count. With `diff.relative`, git would leave out
    // each file outside the package.
    let diff = [
        "-c",
        "diff.relative=false",
        "diff",
        "--name-only",
        "HEAD",
        "--",
    ];
    Some(Checkout {
        commit: git(package, &["rev-parse", "--short=9", "HEAD"])?,
        changed: git(package, &[&diff[..], &SOURCES[..]].concat()).map(|files| !files.is_empty()),
        log: git(package, &["rev-parse", "--git-path", "logs/HEAD"])?,
    })
}

/// Whether cargo's `trim-paths` setting, as a build script gets it in
/// `CARGO_TRIM_PATHS_SCOPE`, keeps the builder's directories out of the program.
pub(crate) fn trims_paths(scope: Option<&str>) -> bool {
    scope.is_some_and(|scopes| {
        scopes
            .split(',')
            .any(|scope| matches!(scope, "object" | "all"))
    })
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(trimmed_paths)");
    if trims_paths(std::env::var("CARGO_TRIM_PATHS_SCOPE").ok().as_deref()) {
        println!("cargo::rustc-cfg=trimmed_paths");
    }
    let release = std::env::var("PROFILE").as_deref() == Ok("release");
    let checkout = release.then(|| checkout(Path::new("."))).flatten();
    let (mut commit, mut changed) = ("unknown", "unknown");
    if let Some(checkout) = &checkout {
        commit = &checkout.commit;
        changed = match checkout.changed {
            Some(true) => "yes",
            Some(false) => "no",
            None => "unknown",
        };
        println!("cargo::rerun-if-changed={}", checkout.log);
    }
    if release {
        // Also without a checkout, so that a build of changed sources looks for
        // one again.
        for path in SOURCES {
            println!("cargo::rerun-if-changed={path}");
        }
    }
    println!("cargo::rustc-env=BUILD_COMMIT={commit}");
    println!("cargo::rustc-env=BUILD_CHANGED={changed}");
}
