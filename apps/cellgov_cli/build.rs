//! Gives a release build of the CLI its source commit, for the head of a boot
//! log. A debug build names none, so that a commit does not build the debug
//! test binaries again.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    // Git can give a hook a GIT_DIR relative to the root of the checkout, and
    // a build script runs in the directory of its package.
    let output = Command::new("git")
        .args(args)
        .env_remove("GIT_DIR")
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_string())
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("PROFILE").as_deref() != Ok("release") {
        return;
    }
    let commit = git(&["rev-parse", "--short=9", "HEAD"]);
    // Git adds a line to this file at each commit and each checkout.
    let log = git(&["rev-parse", "--git-path", "logs/HEAD"]);
    if let (Some(commit), Some(log)) = (commit, log) {
        println!("cargo::rerun-if-changed={log}");
        println!("cargo::rustc-env=BUILD_COMMIT={commit}");
    }
}
