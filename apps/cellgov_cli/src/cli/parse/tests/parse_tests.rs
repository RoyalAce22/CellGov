//! The command tree, driven through `try_parse_from`.

use clap::{CommandFactory, Parser};

use super::*;
use crate::commands::boot::*;
use crate::commands::dev::disasm_count::MAX_DISASM_COUNT;
use crate::commands::dev::*;
use crate::commands::Command;

fn parse(argv: &[&str]) -> Result<Cli, clap::Error> {
    let mut full = vec!["cellgov"];
    full.extend_from_slice(argv);
    Cli::try_parse_from(full)
}

fn err_kind(argv: &[&str]) -> clap::error::ErrorKind {
    parse(argv).expect_err("expected a usage error").kind()
}

#[test]
fn the_tree_is_internally_consistent() {
    Cli::command().debug_assert();
}

#[test]
fn the_binary_is_named_after_the_command_operators_type() {
    assert_eq!(Cli::command().get_name(), "cellgov");
}

/// One invocation of every leaf in the command tree.
const EVERY_LEAF: &[&[&str]] = &[
    &["status"],
    &["firmware", "install", "fw.pup"],
    &["firmware", "list"],
    &["firmware", "show", "4.91"],
    &["firmware", "verify", "4.91"],
    &["firmware", "uninstall", "4.91"],
    &["title", "list"],
    &["title", "show", "NPAA00001"],
    &["title", "verify", "NPAA00001"],
    &["title", "install", "game.pkg"],
    &["title", "install-update", "patch.pkg"],
    &["title", "uninstall", "NPAA00001"],
    &["keys", "show"],
    &["keys", "import", "keys.txt"],
    &["keys", "remove"],
    &["self", "decrypt", "EBOOT.BIN"],
    &["boot", "run", "--title", "synthetic"],
    &["boot", "bench", "--title", "synthetic"],
    &["boot", "bench-once", "--title", "synthetic"],
    &["log", "share", "--output", "boot.txt"],
    &["diff", "compare", "fairness"],
    &["diff", "observations", "a.json", "b.json"],
    &["diff", "diverge", "a.state", "b.state"],
    &["diff", "zoom", "a.state", "b.state", "12"],
    &["explore", "fairness"],
    &["explore", "micro", "ppu_hello"],
    &["scenario", "list"],
    &["scenario", "run", "fairness"],
    &["scenario", "dump", "fairness"],
    &["dev", "disasm", "e.elf", "--vaddr", "0x10000"],
    &["dev", "prx-imports", "m.sprx"],
    &["dev", "funcs", "e.elf"],
    &["dev", "rpcs3-attribute", "--trace", "t.htrc", "--list"],
    &[
        "dev",
        "fixture-gen",
        "--manifest",
        "m.toml",
        "--cellgov",
        "a.json",
        "--rpcs3",
        "b.json",
    ],
    &["dev", "titles-gen"],
    &["dev", "workspace-gen"],
    &["dev", "relations-gen"],
    &["dev", "relations-check", "results.json"],
    &["dev", "gen-manifest", "--title-id", "NPAA00001"],
    &["dev", "record-anchors", "--all"],
];

#[test]
fn every_leaf_parses() {
    for argv in EVERY_LEAF {
        assert!(parse(argv).is_ok(), "{argv:?}");
    }
}

#[test]
fn every_leaf_answers_help() {
    for argv in EVERY_LEAF {
        // `--help` short-circuits before the tree reaches the operands.
        let path: Vec<&str> = argv
            .iter()
            .copied()
            .take_while(|t| !t.starts_with('-'))
            .collect();
        let mut with_help = path.clone();
        with_help.push("--help");
        assert_eq!(
            err_kind(&with_help),
            clap::error::ErrorKind::DisplayHelp,
            "{path:?}"
        );
    }
}

// -- required arguments and conflicts --

#[test]
fn a_boot_needs_exactly_one_title_selector() {
    assert_eq!(
        err_kind(&["boot", "run"]),
        clap::error::ErrorKind::MissingRequiredArgument
    );
    assert_eq!(
        err_kind(&[
            "boot",
            "run",
            "--title",
            "synthetic",
            "--content-id",
            "NPAA00001"
        ]),
        clap::error::ErrorKind::ArgumentConflict
    );
}

#[test]
fn a_firmware_selection_names_the_store_or_a_tree_but_not_both() {
    assert_eq!(
        err_kind(&[
            "boot",
            "bench",
            "--title",
            "synthetic",
            "--fw",
            "4.91",
            "--firmware-dir",
            "d"
        ]),
        clap::error::ErrorKind::ArgumentConflict
    );
}

#[test]
fn recording_a_baseline_runs_no_comparison_so_it_refuses_the_report_flags() {
    for conflicting in [
        vec!["--mode", "strict"],
        vec!["--format", "json"],
        vec!["--against-baseline", "b.json"],
        vec!["--observations-dir", "d"],
    ] {
        let mut argv = vec!["diff", "compare", "fairness", "--save-baseline", "b.json"];
        argv.extend(conflicting.iter().copied());
        assert_eq!(
            err_kind(&argv),
            clap::error::ErrorKind::ArgumentConflict,
            "{conflicting:?}"
        );
    }
}

#[test]
fn an_attribute_query_names_a_mode() {
    assert_eq!(
        err_kind(&["dev", "rpcs3-attribute", "--trace", "t.htrc"]),
        clap::error::ErrorKind::MissingRequiredArgument
    );
    assert_eq!(
        err_kind(&["dev", "rpcs3-attribute", "--list"]),
        clap::error::ErrorKind::MissingRequiredArgument
    );
    assert_eq!(
        err_kind(&["dev", "rpcs3-attribute", "--trace", "t.htrc", "--len", "8"]),
        clap::error::ErrorKind::MissingRequiredArgument,
        "--len describes --addr and says nothing on its own",
    );
}

#[test]
fn boot_bench_all_stands_in_for_the_title_selector_and_alone_takes_a_save_tally() {
    assert!(parse(&["boot", "bench", "--all"]).is_ok());
    assert!(parse(&[
        "boot",
        "bench",
        "--all",
        "--fw",
        "4.93",
        "--game-ver",
        "base"
    ])
    .is_ok());
    for named in [
        ["--title", "synthetic"],
        ["--content-id", "CG_TEST"],
        ["--title-manifest", "t.toml"],
    ] {
        let argv = [&["boot", "bench", "--all"][..], &named[..]].concat();
        assert_eq!(
            err_kind(&argv),
            clap::error::ErrorKind::ArgumentConflict,
            "{argv:?}"
        );
    }
    assert_eq!(
        err_kind(&["boot", "bench"]),
        clap::error::ErrorKind::MissingRequiredArgument
    );
    assert!(parse(&["boot", "bench", "--all", "--save-tally", "t.tsv"]).is_ok());
    for named in [
        ["--title", "synthetic"],
        ["--content-id", "CG_TEST"],
        ["--title-manifest", "t.toml"],
    ] {
        let argv = [&["boot", "bench", "--save-tally", "t.tsv"][..], &named[..]].concat();
        assert_eq!(
            err_kind(&argv),
            clap::error::ErrorKind::ArgumentConflict,
            "{argv:?}: only a sweep has a tally"
        );
    }
    for other in [&["boot", "run"][..], &["boot", "bench-once"][..]] {
        let argv = [other, &["--all"][..]].concat();
        assert_eq!(
            err_kind(&argv),
            clap::error::ErrorKind::UnknownArgument,
            "{argv:?}: only the run set sweeps"
        );
    }
}

#[test]
fn boot_bench_all_with_firmware_dir_reaches_the_usage_refusal() {
    // clap accepts the pair: `sweep::refuse_firmware_dir` names the
    // refusal, and it runs only on a parsed invocation.
    assert!(parse(&["boot", "bench", "--all", "--firmware-dir", "ext"]).is_ok());
    assert_eq!(
        err_kind(&[
            "boot",
            "bench",
            "--all",
            "--firmware-dir",
            "ext",
            "--fw",
            "4.93"
        ]),
        clap::error::ErrorKind::ArgumentConflict
    );
}

#[test]
fn record_anchors_takes_all_or_one_title_and_not_both() {
    assert_eq!(
        err_kind(&["dev", "record-anchors"]),
        clap::error::ErrorKind::MissingRequiredArgument
    );
    assert_eq!(
        err_kind(&["dev", "record-anchors", "--all", "--title", "synthetic"]),
        clap::error::ErrorKind::ArgumentConflict
    );
}

#[test]
fn gen_manifest_takes_exactly_one_of_its_three_record_selectors() {
    assert_eq!(
        err_kind(&["dev", "gen-manifest"]),
        clap::error::ErrorKind::MissingRequiredArgument
    );
    assert!(parse(&["dev", "gen-manifest", "--firmware", "4.93"]).is_ok());
    for pair in [
        ["--record", "r.toml", "--title-id", "X"],
        ["--record", "r.toml", "--firmware", "4.93"],
        ["--title-id", "X", "--firmware", "4.93"],
    ] {
        let argv = [&["dev", "gen-manifest"][..], &pair[..]].concat();
        assert_eq!(
            err_kind(&argv),
            clap::error::ErrorKind::ArgumentConflict,
            "{argv:?}"
        );
    }
    assert_eq!(
        err_kind(&[
            "dev",
            "gen-manifest",
            "--record",
            "r.toml",
            "--installs",
            "d"
        ]),
        clap::error::ErrorKind::ArgumentConflict,
        "--installs only resolves a --title-id or a --firmware",
    );
    for selector in [["--title-id", "X"], ["--firmware", "4.93"]] {
        let argv = [
            &["dev", "gen-manifest"][..],
            &selector[..],
            &["--installs", "d"][..],
        ]
        .concat();
        assert!(parse(&argv).is_ok(), "{argv:?}");
    }
}

#[test]
fn a_dump_skip_without_a_pc_to_skip_is_refused() {
    for skip in ["0", "3"] {
        assert_eq!(
            err_kind(&["boot", "run", "--title", "synthetic", "--dump-skip", skip]),
            clap::error::ErrorKind::MissingRequiredArgument,
            "--dump-skip {skip}"
        );
    }
}

#[test]
fn a_comma_list_flag_reaches_the_command_as_parsed_entries() {
    let cli = parse(&[
        "boot",
        "run",
        "--title",
        "synthetic",
        "--dump-mem-boot",
        "0x1000,0x2000",
        "--dump-mem-fault",
        "0x3000:8,0x4000",
        "--patch-byte",
        "0x5000=ff,0x5001=0",
    ])
    .unwrap();
    let Command::Boot(BootCommand::Run(args)) = cli.command else {
        panic!("expected boot run");
    };
    assert_eq!(
        args.dump_mem_boot.as_deref(),
        Some(&[0x1000u64, 0x2000][..])
    );
    assert_eq!(
        args.dump_mem_fault.as_deref(),
        Some(&[(0x3000u64, 8u64), (0x4000, 0x40)][..])
    );
    assert_eq!(
        args.patch_byte.as_deref(),
        Some(&[(0x5000u64, 0xffu8), (0x5001, 0)][..])
    );
}

#[test]
fn a_comma_list_flag_refuses_an_empty_entry() {
    for argv in [
        vec!["--dump-mem-boot", "0x1000,"],
        vec!["--dump-mem-boot", ",0x1000"],
        vec!["--dump-mem-fault", "0x1000,,0x2000"],
        vec!["--patch-byte", "0x1000=ff,"],
    ] {
        let mut full = vec!["boot", "run", "--title", "synthetic"];
        full.extend(argv.iter().copied());
        assert_eq!(
            err_kind(&full),
            clap::error::ErrorKind::ValueValidation,
            "{argv:?}"
        );
    }
}

#[test]
fn an_observation_manifest_without_an_observation_is_refused() {
    assert_eq!(
        err_kind(&[
            "boot",
            "run",
            "--title",
            "synthetic",
            "--observation-manifest",
            "m.toml"
        ]),
        clap::error::ErrorKind::MissingRequiredArgument
    );
}

#[test]
fn the_anchor_gate_is_dropped_only_where_there_is_one() {
    assert!(parse(&["boot", "bench", "--title", "synthetic", "--no-anchor-check"]).is_ok());
    assert_eq!(
        err_kind(&[
            "boot",
            "bench-once",
            "--title",
            "synthetic",
            "--no-anchor-check"
        ]),
        clap::error::ErrorKind::UnknownArgument
    );
}

#[test]
fn the_run_set_flags_reach_only_the_command_that_has_a_set() {
    assert!(parse(&[
        "boot",
        "bench",
        "--title",
        "t",
        "--runs",
        "5",
        "--strict-perf"
    ])
    .is_ok());
    for flag in [vec!["--runs", "5"], vec!["--strict-perf"]] {
        let mut argv = vec!["boot", "bench-once", "--title", "t"];
        argv.extend_from_slice(&flag);
        assert_eq!(
            err_kind(&argv),
            clap::error::ErrorKind::UnknownArgument,
            "{flag:?}"
        );
    }
}

#[test]
fn a_bench_takes_three_runs_unless_it_is_told_otherwise() {
    let cli = parse(&["boot", "bench", "--title", "t"]).unwrap();
    let Command::Boot(BootCommand::Bench(args)) = cli.command else {
        panic!("expected boot bench");
    };
    assert_eq!(args.runs, crate::game::BENCH_DEFAULT_RUNS);
    assert!(!args.strict_perf);
}

#[test]
fn a_run_count_outside_the_window_is_refused() {
    for count in ["0", "26"] {
        assert_eq!(
            err_kind(&["boot", "bench", "--title", "t", "--runs", count]),
            clap::error::ErrorKind::ValueValidation,
            "--runs {count}"
        );
    }
    assert!(parse(&["boot", "bench", "--title", "t", "--runs", "25"]).is_ok());
}

#[test]
fn a_set_of_one_run_is_inside_the_window() {
    let cli = parse(&["boot", "bench", "--title", "t", "--runs", "1"]).unwrap();
    let Command::Boot(BootCommand::Bench(args)) = cli.command else {
        panic!("expected boot bench");
    };
    assert_eq!(args.runs, 1);
}

#[test]
fn a_run_count_that_is_not_a_decimal_is_refused() {
    for raw in ["", "three", "3.5", "1e2", "-1", "0x3", " 3"] {
        // The attached form, so a leading '-' reaches the parser as a
        // value.
        let flag = format!("--runs={raw}");
        assert_eq!(
            err_kind(&["boot", "bench", "--title", "t", flag.as_str()]),
            clap::error::ErrorKind::ValueValidation,
            "--runs {raw:?}"
        );
    }
}

#[test]
fn the_child_only_flags_still_parse_on_the_set() {
    // Both bench commands share `BenchArgs`. The `exit_code_contract` tests cover the later
    // refusal.
    assert!(parse(&[
        "boot",
        "bench",
        "--title",
        "t",
        "--save-state-trace",
        "t.state",
        "--run-index",
        "2",
    ])
    .is_ok());
}

#[test]
fn a_store_root_is_named_once() {
    assert_eq!(
        err_kind(&[
            "title",
            "install",
            "g.pkg",
            "--output",
            "store",
            "--vfs-root",
            "store/dev_hdd0"
        ]),
        clap::error::ErrorKind::ArgumentConflict
    );
}

fn refusal(argv: &[&str]) -> Option<GlobalRefusal> {
    global_refusal(&parse(argv).expect("clap accepts this invocation"))
}

#[test]
fn a_store_root_named_twice_is_refused_from_either_side_of_the_command() {
    for command in [
        &["firmware", "install", "fw.pup"][..],
        &["keys", "import", "keys.txt"],
        &["keys", "remove"],
        &["keys", "show"],
        &["title", "install", "g.pkg"],
        &["title", "install-update", "patch.pkg"],
        &["title", "uninstall", "NPAA00001"],
    ] {
        let leading = ["--vfs-root", "store/dev_hdd0"];
        let argv = [&leading[..], command, &["--output", "store"]].concat();
        assert_eq!(
            refusal(&argv),
            Some(GlobalRefusal::TwoRoots),
            "clap alone does not catch the leading spelling: {argv:?}"
        );
    }
    let said = GlobalRefusal::TwoRoots.text("title install");
    assert!(
        said.contains("--output") && said.contains("--vfs-root"),
        "{said}"
    );
}

#[test]
fn a_global_the_command_never_reads_is_refused_naming_it() {
    for (argv, flag) in [
        (
            vec!["--vfs-root", "v", "diff", "diverge", "a", "b"],
            "--vfs-root",
        ),
        (
            vec!["--format", "json", "boot", "bench", "--title", "synthetic"],
            "--format",
        ),
        (vec!["--quiet", "diff", "diverge", "a", "b"], "--quiet"),
        (
            vec!["--verbose", "boot", "bench", "--title", "synthetic"],
            "--verbose",
        ),
    ] {
        assert_eq!(
            refusal(&argv),
            Some(GlobalRefusal::Unread(flag)),
            "{argv:?}"
        );
    }
}

#[test]
fn a_global_the_command_reads_passes_the_check() {
    for argv in [
        vec!["--force-ansi", "firmware", "install", "fw.pup"],
        vec!["--force-ansi", "title", "install", "game.pkg"],
        vec!["--force-ansi", "title", "install-update", "patch.pkg"],
        vec!["--format", "json", "diff", "compare", "fairness"],
        vec![
            "--format",
            "json",
            "diff",
            "compare",
            "fairness",
            "--against-baseline",
            "b.json",
        ],
        vec![
            "--no-color",
            "--no-progress",
            "--no-input",
            "--yes",
            "scenario",
            "list",
        ],
        vec!["--quiet", "boot", "bench", "--title", "synthetic"],
        vec!["--quiet", "boot", "bench-once", "--title", "synthetic"],
        vec!["--quiet", "boot", "run", "--title", "synthetic"],
        vec!["--quiet", "dev", "record-anchors", "--all"],
        vec!["--quiet", "firmware", "install", "fw.pup"],
        vec!["--quiet", "title", "install", "game.pkg"],
        vec!["--quiet", "title", "install-update", "patch.pkg"],
        vec!["--verbose", "firmware", "install", "fw.pup"],
        vec!["--vfs-root", "v", "boot", "bench", "--title", "synthetic"],
        // `--installs` with `--title-id` still reads the root.
        vec![
            "dev",
            "gen-manifest",
            "--vfs-root",
            "v",
            "--title-id",
            "NPAA00001",
            "--installs",
            "d",
        ],
    ] {
        assert_eq!(refusal(&argv), None, "{argv:?}");
    }
}

#[test]
fn a_repeated_scalar_flag_is_refused() {
    for argv in [
        vec![
            "boot",
            "bench",
            "--title",
            "synthetic",
            "--fw",
            "3.55",
            "--fw",
            "4.91",
        ],
        vec!["dev", "prx-imports", "m.sprx", "--at", "0x1", "--at", "0x2"],
        vec![
            "diff", "compare", "fairness", "--mode", "strict", "--mode", "events",
        ],
    ] {
        assert_eq!(
            err_kind(&argv),
            clap::error::ErrorKind::ArgumentConflict,
            "{argv:?}"
        );
    }
}

#[test]
fn the_equals_spelling_is_accepted() {
    let cli = parse(&["boot", "bench", "--title=synthetic", "--fw=4.91"]).unwrap();
    let Command::Boot(BootCommand::Bench(args)) = cli.command else {
        panic!("expected boot bench");
    };
    assert_eq!(args.bench.selector.title.as_deref(), Some("synthetic"));
    assert_eq!(args.bench.selection.fw.as_deref(), Some("4.91"));
}

#[test]
fn a_guest_argument_may_spell_a_host_flag() {
    let cli = parse(&[
        "boot",
        "run",
        "--title",
        "synthetic",
        "--guest-arg",
        "--trace",
        "--guest-arg",
        "--fw",
    ])
    .unwrap();
    let Command::Boot(BootCommand::Run(args)) = cli.command else {
        panic!("expected boot run");
    };
    assert_eq!(args.guest_arg, vec!["--trace", "--fw"]);
    assert!(
        !args.trace,
        "the guest value must not switch host tracing on"
    );
    assert_eq!(args.selection.fw, None);
}

#[test]
fn a_global_flag_is_accepted_before_and_after_the_command() {
    let root = std::path::Path::new("vfs/dev_hdd0");
    let before = parse(&[
        "--vfs-root",
        "vfs/dev_hdd0",
        "boot",
        "bench",
        "--title",
        "synthetic",
    ])
    .unwrap();
    let after = parse(&[
        "boot",
        "bench",
        "--title",
        "synthetic",
        "--vfs-root",
        "vfs/dev_hdd0",
    ])
    .unwrap();
    let middle = parse(&[
        "boot",
        "--vfs-root",
        "vfs/dev_hdd0",
        "bench",
        "--title",
        "synthetic",
    ])
    .unwrap();
    for cli in [&before, &after, &middle] {
        assert_eq!(cli.globals.vfs_root.as_deref(), Some(root));
    }
}

/// Every global the tree declares, as argv tokens with their values.
const EVERY_GLOBAL: &[&str] = &[
    "--vfs-root",
    "vfs/dev_hdd0",
    "--format",
    "human",
    "--quiet",
    "--verbose",
    "--no-color",
    "--no-progress",
    "--force-ansi",
    "--no-input",
    "--yes",
];

#[test]
fn every_global_flag_parses_on_a_leaf() {
    let mut argv = vec!["boot", "bench", "--title", "synthetic"];
    argv.extend_from_slice(EVERY_GLOBAL);
    let cli = parse(&argv).unwrap();
    let g = &cli.globals;
    assert_eq!(
        g.vfs_root.as_deref(),
        Some(std::path::Path::new("vfs/dev_hdd0"))
    );
    assert_eq!(g.format, OutputFormat::Human);
    assert!(g.quiet && g.verbose && g.no_color && g.no_progress && g.no_input && g.yes);
    assert!(g.force_ansi && g.render().force_ansi);
}

#[test]
fn a_global_the_tree_declares_reaches_the_invocation_that_parses_them_all() {
    let mut tree = Cli::command();
    tree.build();
    for arg in tree.get_arguments() {
        // Clap injects `--help` and `--version` itself; the tree owns
        // every other global.
        if matches!(
            arg.get_action(),
            clap::ArgAction::Help
                | clap::ArgAction::HelpShort
                | clap::ArgAction::HelpLong
                | clap::ArgAction::Version
        ) {
            continue;
        }
        if !arg.is_global_set() {
            continue;
        }
        let Some(long) = arg.get_long() else {
            continue;
        };
        let spelled = format!("--{long}");
        assert!(
            EVERY_GLOBAL.contains(&spelled.as_str()),
            "{spelled} is a global no invocation here passes"
        );
    }
}

#[test]
fn the_render_decision_is_never_in_machine_mode() {
    let json = parse(&["diff", "compare", "fairness", "--format", "json"]).unwrap();
    assert!(!json.globals.render().json);
    let install = parse(&["firmware", "install", "fw.pup"]).unwrap();
    let reads = install.command.globals_read();
    assert_eq!(reads.format, Reads::No);
    assert_eq!(reads.force_ansi, Reads::Yes);
}

#[test]
fn a_global_that_forbids_an_absent_behaviour_is_accepted_anywhere() {
    for flag in ["--no-color", "--no-progress", "--no-input", "--yes"] {
        assert_eq!(
            refusal(&["diff", "diverge", "a", "b", flag]),
            None,
            "{flag}"
        );
    }
}

#[test]
fn a_global_that_promises_output_is_refused_where_there_is_none() {
    assert!(refusal(&["diff", "diverge", "a", "b", "--quiet"]).is_some());
    assert!(refusal(&["dev", "titles-gen", "--quiet"]).is_some());
    // The boot family answers `--no-progress`, never `--verbose`.
    assert!(refusal(&["boot", "bench", "--title", "synthetic", "--verbose"]).is_some());
    assert!(refusal(&["boot", "run", "--title", "synthetic", "--verbose"]).is_some());
    assert_eq!(
        refusal(&["firmware", "install", "fw.pup", "--verbose"]),
        None
    );
    // `--force-ansi` needs a bar that can animate. `status` has no bar, and a
    // command that streams lines keeps its bar at plain lines.
    for argv in [
        &["boot", "bench", "--title", "synthetic"][..],
        &["boot", "bench-once", "--title", "synthetic"],
        &["boot", "run", "--title", "synthetic"],
        &["dev", "fuzz", "semantic"],
        &["dev", "record-anchors", "--all"],
        &["diff", "diverge", "a", "b"],
        &["status"],
    ] {
        assert_eq!(
            refusal(&[argv, &["--force-ansi"]].concat()),
            Some(GlobalRefusal::Unread("--force-ansi")),
            "{argv:?}"
        );
    }
    for (verb, args, reads_quiet) in [
        ("census", &["--count", "16"][..], true),
        ("census-merge", &["shard0.json"], false),
        (
            "compare",
            &["--baseline", "a.json", "--candidate", "b.json"],
            false,
        ),
        ("evaluate", &["ppu-instruction", "--output", "e.json"], true),
        ("ppu-instruction", &[], true),
        ("ppu-reference", &["fixtures"], false),
        ("ppu-sequence", &[], true),
        (
            "promote",
            &[
                "--artifact",
                "f.json",
                "--regressions",
                "r",
                "--name",
                "n",
                "--summary",
                "s",
                "--profile",
                "debug",
            ],
            false,
        ),
        ("raw", &["ppu", "--count", "16"], true),
        ("replay", &["--artifact", "f.json"], false),
        ("semantic", &[], true),
        ("smoke", &[], true),
        ("spu-documented", &[], false),
        ("spu-instruction", &[], true),
        ("spu-reference", &["fixtures"], false),
        ("spu-sequence", &[], true),
    ] {
        let argv = [&["dev", "fuzz", verb][..], args, &["--quiet"]].concat();
        let expected = if reads_quiet {
            let reporting = [&argv[..], &["--progress"]].concat();
            assert_eq!(refusal(&reporting), None, "{reporting:?}");
            GlobalRefusal::UnreadWithout {
                flag: "--quiet",
                argument: "--progress",
            }
        } else {
            GlobalRefusal::Unread("--quiet")
        };
        assert_eq!(refusal(&argv), Some(expected), "{argv:?}");
    }
}

#[test]
fn a_bad_value_is_a_usage_error_not_a_run() {
    for argv in [
        vec!["dev", "disasm", "e.elf", "--vaddr", "zz"],
        vec![
            "dev", "disasm", "e.elf", "--vaddr", "0x1000", "--count", "0",
        ],
        vec![
            "dev", "disasm", "e.elf", "--vaddr", "0x1000", "--count", "70000",
        ],
        vec![
            "boot",
            "bench",
            "--title",
            "synthetic",
            "--checkpoint",
            "halt",
        ],
        vec!["diff", "zoom", "a", "b", "later"],
    ] {
        assert_eq!(
            err_kind(&argv),
            clap::error::ErrorKind::ValueValidation,
            "{argv:?}"
        );
    }
    // An enum-valued flag names the values it does take instead.
    assert_eq!(
        err_kind(&["diff", "compare", "fairness", "--mode", "loose"]),
        clap::error::ErrorKind::InvalidValue
    );
}

#[test]
fn a_disasm_count_takes_the_ceiling_and_refuses_the_step_past_it() {
    let at_ceiling = MAX_DISASM_COUNT.to_string();
    let past_ceiling = (MAX_DISASM_COUNT + 1).to_string();
    let cli = parse(&[
        "dev",
        "disasm",
        "e.elf",
        "--vaddr",
        "0x1000",
        "--count",
        at_ceiling.as_str(),
    ])
    .unwrap();
    let Command::Dev(DevCommand::Disasm(args)) = cli.command else {
        panic!("expected dev disasm");
    };
    assert_eq!(args.count, MAX_DISASM_COUNT);
    assert_eq!(
        err_kind(&[
            "dev",
            "disasm",
            "e.elf",
            "--vaddr",
            "0x1000",
            "--count",
            past_ceiling.as_str(),
        ]),
        clap::error::ErrorKind::ValueValidation
    );
}

#[test]
fn a_vfs_root_is_refused_where_nothing_reads_one() {
    for argv in [&["diff", "diverge", "a", "b"][..], &["scenario", "list"]] {
        assert_eq!(
            refusal(&[argv, &["--vfs-root", "v"]].concat()),
            Some(GlobalRefusal::Unread("--vfs-root")),
            "{argv:?}"
        );
    }
}

#[test]
fn a_vfs_root_reaches_every_command_that_reads_the_store_or_a_guest_image() {
    let lines = [
        "boot bench --title synthetic",
        "boot bench-once --title synthetic",
        "boot run --title synthetic",
        "dev disasm e.elf --vaddr 0x1000",
        "dev fixture-gen --manifest m.toml --cellgov a.json --rpcs3 b.json",
        "dev funcs e.elf",
        "dev gen-manifest --title-id NPAA00001",
        "dev hypercall-census e.elf --fw 4.93 --pup-sha256 0",
        "dev lv2-census e.elf --fw 4.93 --pup-sha256 0",
        "dev lv2-discover e.elf",
        "dev oracle-gap",
        "dev ppu-census --all",
        "dev prx-imports m.sprx",
        "dev repository-census e.elf --fw 4.93 --pup-sha256 0",
        "dev spu-census --all",
        "dev spu-disasm e.elf",
        "explore title --title synthetic",
        "firmware install fw.pup",
        "firmware kernels",
        "firmware list",
        "firmware show 4.91",
        "firmware uninstall 4.91",
        "firmware verify 4.91",
        "firmware verify-pups pups",
        "keys import keys.txt",
        "keys remove",
        "keys show",
        "log share --output boot.txt",
        "self decrypt EBOOT.BIN",
        "status",
        "title install game.pkg",
        "title install-update patch.pkg",
        "title list",
        "title show NPAA00001",
        "title uninstall NPAA00001",
        "title verify NPAA00001",
    ];
    let decrypt_only: &[&str] = if cfg!(feature = "decrypt") {
        &[
            "dev caller-census --all",
            "dev lv2-extract --output-dir out",
        ]
    } else {
        &[]
    };
    for line in lines.iter().chain(decrypt_only) {
        let argv: Vec<&str> = line.split_whitespace().collect();
        let cli = parse(&argv).unwrap_or_else(|e| panic!("{line}: {e}"));
        assert_eq!(cli.command.globals_read().vfs_root, Reads::Yes, "{line}");
    }
}

#[test]
fn a_refusal_names_the_command_that_was_typed() {
    for (argv, text) in [
        (
            ["cellgov", "--vfs-root", "v", "dev", "cli-gen"],
            "`dev cli-gen` does not read `--vfs-root`",
        ),
        (
            ["cellgov", "explore", "fairness", "--vfs-root", "v"],
            "`explore` does not read `--vfs-root`",
        ),
        (
            ["cellgov", "scenario", "list", "--format", "json"],
            "`scenario list` does not read `--format`",
        ),
    ] {
        let (cli, path) = parse_with_path(&argv.map(str::to_string)).unwrap();
        let refusal = global_refusal(&cli).unwrap_or_else(|| panic!("{argv:?} was accepted"));
        assert_eq!(refusal.text(&path), text);
    }
}

#[test]
fn a_global_that_one_form_of_a_command_ignores_is_refused_for_that_form() {
    let install = ["firmware", "install", "fw.pup"];
    let kernel_boot = [
        "dev",
        "repository-census",
        "kernel.elf",
        "--fw",
        "4.93",
        "--pup-sha256",
        "0",
    ];
    let manifest = ["dev", "gen-manifest", "--firmware", "4.93"];
    for (command, form, flag, text) in [
        (
            &manifest[..],
            &["--installs", "d"][..],
            &["--vfs-root", "v"][..],
            "`dev gen-manifest` with `--firmware` and `--installs` does not read `--vfs-root`",
        ),
        (
            &kernel_boot,
            &["--no-guest-output"],
            &["--quiet"],
            "`dev repository-census` with `--no-guest-output` does not read `--quiet`",
        ),
        (
            &["diff", "compare", "fairness"],
            &["--save-baseline", "b.json"],
            &["--format", "json"],
            "`diff compare` with `--save-baseline` does not read `--format`",
        ),
        (
            &install,
            &["--kernel-only"],
            &["--force-ansi"],
            "`firmware install` with `--kernel-only` does not read `--force-ansi`",
        ),
        (
            &install,
            &["--kernel-only"],
            &["--quiet"],
            "`firmware install` with `--kernel-only` does not read `--quiet`",
        ),
        (
            &install,
            &["--kernel-only"],
            &["--verbose"],
            "`firmware install` with `--kernel-only` does not read `--verbose`",
        ),
        (
            &["keys", "show"],
            &["keys.toml"],
            &["--vfs-root", "v"],
            "`keys show` with `<PATH>` does not read `--vfs-root`",
        ),
        (
            &["log", "share", "--output", "boot.txt"],
            &["--log-dir", "d"],
            &["--vfs-root", "v"],
            "`log share` with `--log-dir` does not read `--vfs-root`",
        ),
        (
            &["status"],
            &["--format", "json"],
            &["--quiet"],
            "`status` with `--format json` does not read `--quiet`",
        ),
    ] {
        // The flag goes first: clap itself refuses some of these pairs when it goes last.
        assert_eq!(
            refusal(&[flag, command].concat()),
            None,
            "{command:?} {flag:?}"
        );
        assert_eq!(
            refusal(&[command, form].concat()),
            None,
            "{command:?} {form:?}"
        );
        let argv = [&["cellgov"][..], flag, command, form].concat();
        let argv: Vec<String> = argv.iter().map(ToString::to_string).collect();
        let (cli, path) = parse_with_path(&argv).unwrap();
        let refusal = global_refusal(&cli).unwrap_or_else(|| panic!("{argv:?} was accepted"));
        assert_eq!(refusal.text(&path), text);
    }
}

#[test]
fn a_fuzz_campaign_reads_force_ansi_only_with_its_progress_bar() {
    let argv = ["cellgov", "dev", "fuzz", "spu-sequence", "--force-ansi"];
    assert_eq!(refusal(&[&argv[1..], &["--progress"]].concat()), None);
    let (cli, path) = parse_with_path(&argv.map(str::to_string)).unwrap();
    assert_eq!(
        global_refusal(&cli).map(|refusal| refusal.text(&path)),
        Some(
            "`dev fuzz spu-sequence` without `--progress` does not read `--force-ansi`".to_string()
        )
    );
}

#[test]
fn keys_show_takes_a_path_or_a_store_and_not_both() {
    assert_eq!(
        err_kind(&["keys", "show", "keys.toml", "--output", "store"]),
        clap::error::ErrorKind::ArgumentConflict
    );
}

#[test]
fn a_format_is_read_only_where_a_report_is_rendered() {
    let rendered = [
        vec!["diff", "compare", "fairness"],
        vec!["diff", "observations", "a.json", "b.json"],
        vec!["explore", "fairness"],
    ];
    for argv in rendered {
        let cli = parse(&argv).unwrap();
        assert_eq!(cli.command.globals_read().format, Reads::Yes, "{argv:?}");
    }
    for argv in [
        vec!["boot", "bench", "--title", "synthetic"],
        vec!["diff", "diverge", "a", "b"],
        vec!["dev", "titles-gen"],
    ] {
        let cli = parse(&argv).unwrap();
        assert_eq!(cli.command.globals_read().format, Reads::No, "{argv:?}");
    }
}

/// The rendered long help of the command reached by `path`.
///
/// clap propagates a global argument into its subcommands during the
/// build, so this helper builds the tree before it walks `path`.
fn help_of(path: &[&str]) -> String {
    let mut command = Cli::command();
    command.build();
    for name in path {
        command = command
            .find_subcommand(name)
            .unwrap_or_else(|| panic!("no subcommand {name} under {path:?}"))
            .clone();
    }
    command.render_long_help().to_string()
}

#[test]
fn a_leaf_help_shows_the_globals_that_reach_it() {
    let help = help_of(&["dev", "disasm"]);
    assert!(
        help.contains("--vfs-root"),
        "a built leaf renders the globals propagated into it:
{help}"
    );
}

#[test]
fn the_top_level_help_states_the_exit_code_contract() {
    let help = Cli::command().render_long_help().to_string();
    for line in [
        "0    success",
        "2    usage error",
        "5    a boot moved off",
        ">=10",
    ] {
        assert!(help.contains(line), "top-level help is missing {line:?}");
    }
}

#[test]
fn every_command_that_reads_an_sce_input_carries_the_shared_note() {
    for path in [
        vec!["dev", "disasm"],
        vec!["dev", "prx-imports"],
        vec!["dev", "funcs"],
        vec!["self", "decrypt"],
    ] {
        let help = help_of(&path);
        assert!(
            help.contains(crate::cli::self_load::SCE_INPUT_USAGE_NOTE),
            "{path:?} help is missing the SCE input note:\n{help}"
        );
    }
}

#[test]
fn the_sce_note_claims_a_decrypt_path_only_when_the_build_has_one() {
    let help = help_of(&["dev", "disasm"]);
    let has_decrypt = cfg!(feature = "decrypt");
    for claim in crate::cli::self_load::DECRYPTION_CLAIMS {
        assert_eq!(
            help.contains(claim),
            has_decrypt,
            "disasm help and the build disagree over '{claim}':\n{help}"
        );
    }
}

mod uninstall_scope_tests {
    use super::*;

    fn uninstall(argv: &[&str]) -> Result<Cli, clap::Error> {
        let mut full = vec!["title", "uninstall", "NPAA00001"];
        full.extend_from_slice(argv);
        super::parse(&full)
    }

    #[test]
    fn two_scope_flags_are_refused_before_a_scope_is_chosen() {
        for argv in [
            vec!["--ver", "02.51", "--updates"],
            vec!["--ver", "02.51", "--all"],
            vec!["--updates", "--all"],
            vec!["--ver", "02.51", "--updates", "--all"],
        ] {
            let kind = uninstall(&argv).expect_err("expected a usage error").kind();
            assert_eq!(kind, clap::error::ErrorKind::ArgumentConflict, "{argv:?}");
        }
    }

    #[test]
    fn one_scope_flag_parses() {
        for argv in [
            vec![],
            vec!["--ver", "02.51"],
            vec!["--updates"],
            vec!["--all"],
        ] {
            assert!(uninstall(&argv).is_ok(), "{argv:?}");
        }
    }
}

mod store_read_globals_tests {
    use super::*;

    fn refusal(argv: &[&str]) -> Option<GlobalRefusal> {
        let mut full = vec!["cellgov"];
        full.extend_from_slice(argv);
        global_refusal(&Cli::try_parse_from(full).expect("the invocation parses"))
    }

    #[test]
    fn status_takes_quiet_because_it_drops_its_next_step_hint() {
        assert_eq!(refusal(&["--quiet", "status"]), None);
    }

    #[test]
    fn every_read_verb_takes_a_format() {
        for argv in [
            vec!["--format", "json", "status"],
            vec!["--format", "json", "firmware", "list"],
            vec!["--format", "json", "firmware", "show", "4.91"],
            vec!["--format", "json", "firmware", "verify", "4.91"],
            vec!["--format", "json", "title", "list"],
            vec!["--format", "json", "title", "show", "NPAA00001"],
            vec!["--format", "json", "title", "verify", "NPAA00001"],
        ] {
            assert_eq!(refusal(&argv), None, "{argv:?}");
        }
    }

    #[test]
    fn a_removal_renders_no_report_so_it_refuses_a_format() {
        for argv in [
            vec!["--format", "json", "firmware", "uninstall", "4.91"],
            vec!["--format", "json", "keys", "remove"],
            vec!["--format", "json", "title", "uninstall", "NPAA00001"],
        ] {
            assert_eq!(
                refusal(&argv),
                Some(GlobalRefusal::Unread("--format")),
                "{argv:?}"
            );
        }
    }
}
