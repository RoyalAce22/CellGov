//! `dev repository-census` writes no log when it refuses its inputs.

use std::process::Command;

use cellgov_testkit::scratch::scratch_labeled;

/// The PUP of firmware 3.55 in the committed PUP table.
const PUP_355: &str = "334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192";

#[test]
fn a_census_that_refuses_its_inputs_leaves_no_log() {
    let scratch = scratch_labeled("repository_census_log");
    let kernel = scratch.join("kernel.elf");
    std::fs::write(&kernel, b"\x7fELF").expect("write the kernel");
    let tree = scratch.join("dev_flash");
    std::fs::create_dir(&tree).expect("create the tree");
    let log = scratch.join("log");

    let unknown = "0".repeat(64);
    let rows = [
        ("another firmware", "3.41", PUP_355, false, "3.41"),
        (
            "a tree with no manifest",
            "3.55",
            PUP_355,
            true,
            "firmware.toml",
        ),
        (
            "another kernel",
            "3.55",
            PUP_355,
            false,
            "is not the kernel",
        ),
        ("an unknown PUP", "3.55", &unknown, false, &unknown),
    ];
    for (row, fw, pup_sha256, with_tree, named) in rows {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cellgov"));
        command
            .args(["dev", "repository-census", "--fw", fw])
            .args(["--pup-sha256", pup_sha256, "--log-dir"])
            .arg(&log)
            .arg("--output-dir")
            .arg(scratch.join("tables"));
        if with_tree {
            command.arg("--dev-flash").arg(&tree);
        }
        let result = command
            .arg(&kernel)
            .arg("--vfs-root")
            .arg(scratch.join("dev_hdd0"))
            .env_remove("CELLGOV_PS3_VFS_ROOT")
            .output()
            .expect("run repository-census");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.code(), Some(1), "{row}: {stderr}");
        let refusal = stderr
            .lines()
            .find(|line| line.contains("repository-census: "))
            .unwrap_or_else(|| panic!("{row}: {stderr}"));
        assert!(refusal.contains(named), "{row}: {refusal}");
        assert!(!log.exists(), "{row}: the refused census left a log");
    }
}
