//! Convention guard: the console package a microtest's `build.sh` builds
//! and the `[ps3]` facts its manifest declares name the same test, the
//! same result file and the same sibling files.
//!
//! The PPU program writes its CGOV frame to the file `package_ps3.sh`
//! names from the `<name>` argument; the runner reads the file the
//! manifest derives. The two rules live in two languages, so this test
//! holds them together.

use std::fs;
use std::path::{Path, PathBuf};

use cellgov_compare::manifest;

/// How a `build.sh` with its own steps invokes the packaging script.
const PACKAGE_CALL: &str = "bash \"$COMMON/package_ps3.sh\" ";

/// The `build.sh` line that runs the shared build driver, which invokes
/// the packaging script with the test's settings.
const DRIVER_LINE: &str = ". \"${COMMON:-/src/../../support/common}/build_microtest.sh\"";

/// The sibling the driver packages for an SPU program it does not embed.
const DRIVER_SPU_SIBLING: &str = "spu_main.elf";

/// The one line of `package_ps3.sh` that names the result file.
const RESULT_FILE_RULE: &str = "RESULT_FILE=\"/dev_hdd0/tmp/cgov_${NAME}.bin\"";

/// The line of `package_ps3.sh` that names the result file under the
/// deployed USRDIR, where the runner fetches it for a manifest with
/// `[ps3] result_in_usrdir`.
const USRDIR_RESULT_FILE_RULE: &str =
    "RESULT_FILE=\"/dev_hdd0/game/$APPID/USRDIR/cgov_${NAME}.bin\"";

/// The build-script setting that moves the result file under the
/// deployed USRDIR; the manifest's `[ps3] result_in_usrdir` must match it.
const USRDIR_RESULT_SETTING: &str = "CGOV_PS3_RESULT_IN_USRDIR=1";

/// Floor on the packaged population, so a matcher that finds nothing
/// reads as broken rather than as a tidied tree.
const MIN_PACKAGED_TESTS: usize = 20;

fn micro_root() -> PathBuf {
    cellgov_micro_suite::micro_suite!().dir().to_path_buf()
}

/// The packaging call of one build script.
#[derive(Debug, PartialEq, Eq)]
struct PackageCall {
    /// The `<name>` argument.
    name: String,
    /// The sibling arguments, by file name.
    siblings: Vec<String>,
}

fn package_call(script: &str) -> Option<PackageCall> {
    let Some(line) = script
        .lines()
        .map(str::trim_start)
        .find(|l| l.starts_with(PACKAGE_CALL))
    else {
        return driver_call(script);
    };
    let args: Vec<&str> = line[PACKAGE_CALL.len()..].split_whitespace().collect();
    let name = (*args.first()?).to_string();
    let siblings = args
        .iter()
        .skip(2)
        .map(|arg| {
            let arg = arg.trim_matches('"');
            arg.rsplit('/').next().unwrap_or(arg).to_string()
        })
        .collect();
    Some(PackageCall { name, siblings })
}

/// The packaging call the driver makes for a script that runs it: the
/// `NAME` setting, and `spu_main.elf` when the `SPU` setting builds an
/// SPU program that `SPU_EMBED` leaves out of the PPU program.
fn driver_call(script: &str) -> Option<PackageCall> {
    if !script.lines().any(|l| l.trim() == DRIVER_LINE) {
        return None;
    }
    let name = setting(script, "NAME")?.to_string();
    let spu = setting(script, "SPU").unwrap_or("none");
    let embed = setting(script, "SPU_EMBED").unwrap_or("none");
    let siblings = if spu != "none" && embed == "none" {
        vec![DRIVER_SPU_SIBLING.to_string()]
    } else {
        Vec::new()
    };
    Some(PackageCall { name, siblings })
}

/// The value of the first `<key>=<value>` line of `script`.
fn setting<'a>(script: &'a str, key: &str) -> Option<&'a str> {
    script
        .lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
}

/// Every microtest directory, in name order. A family's directory is
/// listed once.
fn microtest_dirs() -> Vec<PathBuf> {
    let dirs: std::collections::BTreeSet<PathBuf> = cellgov_micro_suite::micro_suite!()
        .microtests()
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .map(|entry| entry.dir)
        .collect();
    dirs.into_iter().collect()
}

/// The packaged names of the microtest in `dir`, each with the manifest
/// that the runner reads for it: one for a microtest, one per case for a
/// family. `call` is the name argument of its packaging call. The result
/// is `None` when the call names a family case and the script does not
/// build the name from the family and the row.
fn packaged_names(
    dir: &Path,
    script: &str,
    call: &str,
) -> Option<Vec<(String, manifest::ConsoleManifest)>> {
    let Some(cases) = cellgov_micro_suite::family_cases(dir).unwrap_or_else(|e| panic!("{e}"))
    else {
        let m =
            manifest::load_console(&dir.join("manifest.toml")).expect("the parse test covers this");
        return Some(vec![(call.to_string(), m)]);
    };
    let family = manifest::load_console(&dir.join("manifest.toml"))
        .expect("the parse test covers this")
        .test
        .name;
    let lines: Vec<&str> = script.lines().map(str::trim).collect();
    let builds_the_name = call == FAMILY_CASE_NAME
        && lines.contains(&format!("FAMILY={family}").as_str())
        && lines.contains(&FAMILY_CASE_RULE);
    builds_the_name.then(|| {
        cases
            .iter()
            .map(|case| {
                let row = case.row.as_deref().expect("a family case has a row");
                let m = manifest::load_console_entry(case).expect("the parse test covers this");
                (format!("{family}_{row}"), m)
            })
            .collect()
    })
}

/// The packaging name of a family case, as the `build.sh` loop spells it.
const FAMILY_CASE_NAME: &str = "\"$CASE\"";

/// The `build.sh` line that names each case of a family from its row.
const FAMILY_CASE_RULE: &str = "CASE=\"${FAMILY}_${ROW}\"";

fn dir_name(dir: &Path) -> String {
    dir.file_name()
        .expect("a microtest directory has a name")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn the_call_parser_reads_the_name_and_the_sibling_file_names() {
    assert_eq!(
        package_call(
            "set -e\nbash \"$COMMON/package_ps3.sh\" spu_dma_list /src/ppu/main.c \"$OUT/spu_main.elf\"\n"
        ),
        Some(PackageCall {
            name: "spu_dma_list".to_string(),
            siblings: vec!["spu_main.elf".to_string()],
        })
    );
    assert_eq!(
        package_call("bash \"$COMMON/package_ps3.sh\" rsx_semaphore_post /src/ppu/main.c"),
        Some(PackageCall {
            name: "rsx_semaphore_post".to_string(),
            siblings: Vec::new(),
        })
    );
    assert_eq!(
        package_call("bash \"$COMMON/package_ps3.sh\" process_spawn_wait /src/ppu/parent.c \"$OUT/child.self\""),
        Some(PackageCall {
            name: "process_spawn_wait".to_string(),
            siblings: vec!["child.self".to_string()],
        })
    );
    assert_eq!(package_call("echo \"=== Build complete ===\"\n"), None);
    let driver = format!("{DRIVER_LINE}\n");
    assert_eq!(
        package_call(&format!("NAME=spu_dma_list\nSPU=c\n{driver}")),
        Some(PackageCall {
            name: "spu_dma_list".to_string(),
            siblings: vec!["spu_main.elf".to_string()],
        })
    );
    assert_eq!(
        package_call(&format!(
            "NAME=spu_raw_lifecycle\nSPU=asm\nSPU_EMBED=words\n{driver}"
        )),
        Some(PackageCall {
            name: "spu_raw_lifecycle".to_string(),
            siblings: Vec::new(),
        })
    );
    assert_eq!(
        package_call(&format!("    NAME=\"$CASE\"\n    {driver}")),
        Some(PackageCall {
            name: "\"$CASE\"".to_string(),
            siblings: Vec::new(),
        })
    );
    assert_eq!(package_call("NAME=ppu_addc_xer\n"), None);
}

#[test]
fn every_microtest_manifest_parses_with_its_ps3_facts() {
    let dirs = microtest_dirs();
    assert!(
        dirs.len() >= MIN_PACKAGED_TESTS,
        "only {} microtest manifests found under {}",
        dirs.len(),
        micro_root().display()
    );
    for dir in dirs {
        let path = dir.join("manifest.toml");
        let m = manifest::load_console(&path)
            .unwrap_or_else(|e| panic!("{} does not parse: {e}", path.display()));
        assert_eq!(
            m.test.name,
            dir_name(&dir),
            "{} names a test other than its directory",
            path.display()
        );
    }
}

#[test]
fn every_build_script_packages_the_test_its_manifest_declares() {
    let mut packaged = 0usize;
    let mut problems = Vec::new();
    for dir in microtest_dirs() {
        let script_path = dir.join("build.sh");
        if !script_path.is_file() {
            continue;
        }
        let script = fs::read_to_string(&script_path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", script_path.display()));
        let Some(call) = package_call(&script) else {
            problems.push(format!(
                "  {}: no `{PACKAGE_CALL}<name> ...` line and no NAME setting \
                 before `{DRIVER_LINE}`",
                script_path.display()
            ));
            continue;
        };
        packaged += 1;
        let Some(names) = packaged_names(&dir, &script, &call.name) else {
            problems.push(format!(
                "  {}: a family build packages {:?}, not {FAMILY_CASE_NAME} from \
                 FAMILY=<test name> and {FAMILY_CASE_RULE}",
                script_path.display(),
                call.name
            ));
            continue;
        };
        for (name, m) in names {
            package_problems(&script_path, &script, &call, &name, &m, &mut problems);
        }
    }
    assert!(
        packaged >= MIN_PACKAGED_TESTS,
        "gate went vacuous: only {packaged} build scripts package a test"
    );
    assert!(
        problems.is_empty(),
        "build scripts and manifests disagree:\n{}",
        problems.join("\n")
    );
}

/// The disagreements between one packaged `name` of the build script at
/// `script_path` and the manifest `m` the runner reads for it.
fn package_problems(
    script_path: &Path,
    script: &str,
    call: &PackageCall,
    name: &str,
    m: &manifest::ConsoleManifest,
    problems: &mut Vec<String>,
) {
    if name != m.test.name {
        problems.push(format!(
            "  {}: packages {:?} but the manifest is {:?}",
            script_path.display(),
            name,
            m.test.name
        ));
    }
    let written = format!("cgov_{name}.bin");
    if m.result_file_name() != written {
        problems.push(format!(
            "  {}: the ELF writes {written} but the manifest derives {}",
            script_path.display(),
            m.result_file_name()
        ));
    }
    let writes_in_usrdir = script
        .lines()
        .any(|l| l.contains(USRDIR_RESULT_SETTING) && !l.trim_start().starts_with('#'));
    if writes_in_usrdir != m.ps3.result_in_usrdir {
        problems.push(format!(
            "  {}: the build {} {USRDIR_RESULT_SETTING} but the manifest's \
             result_in_usrdir is {}",
            script_path.display(),
            if writes_in_usrdir {
                "sets"
            } else {
                "does not set"
            },
            m.ps3.result_in_usrdir
        ));
    }
    if call.siblings != m.ps3.files {
        problems.push(format!(
            "  {}: packages siblings {:?} but the manifest declares files {:?}",
            script_path.display(),
            call.siblings,
            m.ps3.files
        ));
    }
}

#[test]
fn the_package_script_names_the_result_file_the_parser_derives() {
    let path = cellgov_micro_suite::micro_suite!()
        .common_dir()
        .join("package_ps3.sh");
    let script =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    assert!(
        script.lines().any(|line| line == RESULT_FILE_RULE),
        "{} no longer carries `{RESULT_FILE_RULE}`; the parser's default in \
         Manifest::result_file_name derives cgov_<name>.bin from the same name",
        path.display()
    );
    assert!(
        script
            .lines()
            .any(|line| line.trim_start() == USRDIR_RESULT_FILE_RULE),
        "{} no longer carries `{USRDIR_RESULT_FILE_RULE}`; the runner fetches \
         <usrdir>/cgov_<name>.bin for a manifest with [ps3] result_in_usrdir",
        path.display()
    );
    let m = manifest::parse_console(
        "[test]\nname = \"sample\"\n[observe]\n[expect]\noutcome = \"completed\"\n",
    )
    .expect("parse");
    assert_eq!(m.result_file_name(), "cgov_sample.bin");
}

/// A console manifest named `sample`, with `ps3` appended verbatim.
fn console_manifest(ps3: &str) -> manifest::ConsoleManifest {
    manifest::parse_console(&format!(
        "[test]\nname = \"sample\"\n[observe]\n[expect]\noutcome = \"completed\"\n{ps3}\n"
    ))
    .expect("parse")
}

/// The problems of the build script `script` that packages `name` with
/// `siblings`, against `m`.
fn problems_for(
    script: &str,
    name: &str,
    siblings: &[&str],
    m: &manifest::ConsoleManifest,
) -> Vec<String> {
    let call = PackageCall {
        name: name.to_string(),
        siblings: siblings.iter().map(|s| (*s).to_string()).collect(),
    };
    let mut problems = Vec::new();
    package_problems(Path::new("build.sh"), script, &call, name, m, &mut problems);
    problems
}

#[test]
fn the_call_parser_reads_an_indented_packaging_call() {
    assert_eq!(
        package_call(
            "for x in a; do\n    bash \"$COMMON/package_ps3.sh\" sample /src/ppu/main.c \"$OUT/spu_main.elf\"\ndone\n"
        ),
        Some(PackageCall {
            name: "sample".to_string(),
            siblings: vec!["spu_main.elf".to_string()],
        })
    );
}

#[test]
fn package_problems_is_silent_for_a_build_that_matches_its_manifest() {
    let m = console_manifest("[ps3]\nfiles = [\"spu_main.elf\"]\nresult_in_usrdir = true\n");
    assert_eq!(
        problems_for(
            "CGOV_PS3_RESULT_IN_USRDIR=1\n",
            "sample",
            &["spu_main.elf"],
            &m
        ),
        Vec::<String>::new()
    );
    let plain = console_manifest("");
    assert_eq!(
        problems_for("# CGOV_PS3_RESULT_IN_USRDIR=1\n", "sample", &[], &plain),
        Vec::<String>::new()
    );
}

#[test]
fn package_problems_reports_a_name_the_manifest_does_not_declare() {
    let m = console_manifest("");
    assert_eq!(
        problems_for("", "other", &[], &m),
        [
            "  build.sh: packages \"other\" but the manifest is \"sample\"",
            "  build.sh: the ELF writes cgov_other.bin but the manifest derives cgov_sample.bin",
        ]
    );
}

#[test]
fn package_problems_reports_a_usrdir_setting_the_manifest_does_not_match() {
    let in_usrdir = console_manifest("[ps3]\nresult_in_usrdir = true\n");
    assert_eq!(
        problems_for("", "sample", &[], &in_usrdir),
        [format!(
            "  build.sh: the build does not set {USRDIR_RESULT_SETTING} but the manifest's \
             result_in_usrdir is true"
        )]
    );
    let plain = console_manifest("");
    assert_eq!(
        problems_for("CGOV_PS3_RESULT_IN_USRDIR=1\n", "sample", &[], &plain),
        [format!(
            "  build.sh: the build sets {USRDIR_RESULT_SETTING} but the manifest's \
             result_in_usrdir is false"
        )]
    );
}

#[test]
fn package_problems_reports_siblings_the_manifest_does_not_declare() {
    let m = console_manifest("[ps3]\nfiles = [\"spu_main.elf\"]\n");
    assert_eq!(
        problems_for("", "sample", &[], &m),
        ["  build.sh: packages siblings [] but the manifest declares files [\"spu_main.elf\"]"]
    );
}

#[test]
fn a_family_build_packages_each_case_only_when_it_names_the_case_from_its_row() {
    let family = cellgov_micro_suite::micro_suite!()
        .microtests()
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .find(|entry| entry.row.is_some() && entry.dir.join("build.sh").is_file())
        .expect("some family has a build script");
    let dir = family.dir;
    let script = fs::read_to_string(dir.join("build.sh"))
        .unwrap_or_else(|e| panic!("cannot read the build script of {}: {e}", dir.display()));
    let name = manifest::load_console(&dir.join("manifest.toml"))
        .expect("the parse test covers this")
        .test
        .name;
    let cases = cellgov_micro_suite::family_cases(&dir)
        .unwrap_or_else(|e| panic!("{e}"))
        .expect("the entry is a family case");

    let packaged = packaged_names(&dir, &script, FAMILY_CASE_NAME)
        .expect("the family's own build script names each case from its row");
    assert_eq!(packaged.len(), cases.len());
    assert!(!packaged.is_empty(), "the family has no case");
    for (packaged_name, m) in &packaged {
        assert!(
            packaged_name.starts_with(&format!("{name}_")),
            "{packaged_name}"
        );
        assert_eq!(*packaged_name, m.test.name);
    }

    assert!(packaged_names(&dir, &script, "\"$OTHER\"").is_none());
    let other_family = script.replace(&format!("FAMILY={name}"), "FAMILY=other");
    assert!(packaged_names(&dir, &other_family, FAMILY_CASE_NAME).is_none());
    let no_row = script.replace(FAMILY_CASE_RULE, "CASE=\"${FAMILY}\"");
    assert!(packaged_names(&dir, &no_row, FAMILY_CASE_NAME).is_none());
}
