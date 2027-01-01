//! Shared examples for `--help` and `docs/cli/`.

/// One command's example block.
pub(crate) struct Examples {
    /// Space-separated path below `cellgov`; empty for the root.
    pub path: &'static str,
    /// Invocations, each a complete command line.
    pub lines: &'static [&'static str],
}

/// Upper bound on one command's example block: a leaf leads with 1-3
/// invocations.
#[cfg(test)]
pub(crate) const MAX_EXAMPLES: usize = 3;

/// Every command that leads its help with invocations: the root, and
/// each leaf. A noun's help is its verb list, so nouns have no entry.
pub(crate) const EXAMPLES: &[Examples] = &[
    Examples {
        path: "",
        lines: &[
            "cellgov title install dumps/NPUA80001/flow.pkg --rap dumps/NPUA80001/flow.rap",
            "cellgov boot bench --title flow --fw 4.93",
            "cellgov diff observations cellgov.json rpcs3.json",
        ],
    },
    Examples {
        path: "status",
        lines: &["cellgov status", "cellgov status --format json"],
    },
    Examples {
        path: "firmware install",
        lines: &[
            "cellgov firmware install dumps/firmware/PS3UPDAT.PUP",
            "cellgov firmware install dumps/firmware/PS3UPDAT.PUP --force --verbose",
            "cellgov firmware install dumps/firmware/PS3UPDAT.PUP --kernel-only",
        ],
    },
    Examples {
        path: "firmware list",
        lines: &[
            "cellgov firmware list",
            "cellgov firmware list --format json",
        ],
    },
    Examples {
        path: "firmware show",
        lines: &["cellgov firmware show 4.93"],
    },
    Examples {
        path: "firmware verify",
        lines: &[
            "cellgov firmware verify 4.93",
            "cellgov firmware verify 4.93 --format json",
        ],
    },
    Examples {
        path: "firmware verify-pups",
        lines: &["cellgov firmware verify-pups dumps/firmware"],
    },
    Examples {
        path: "firmware kernels",
        lines: &[
            "cellgov firmware kernels",
            "cellgov firmware kernels --format json",
        ],
    },
    Examples {
        path: "firmware uninstall",
        lines: &[
            "cellgov firmware uninstall 4.93 --dry-run",
            "cellgov firmware uninstall 4.93 --verify",
        ],
    },
    Examples {
        path: "title install",
        lines: &[
            "cellgov title install dumps/NPUA80001/flow.pkg --rap dumps/NPUA80001/flow.rap",
            "cellgov title install dumps/BCES00664/wipeout.iso",
        ],
    },
    Examples {
        path: "title install-update",
        lines: &["cellgov title install-update dumps/NPUA80068/sshd-1.02.pkg"],
    },
    Examples {
        path: "title list",
        lines: &["cellgov title list", "cellgov title list --format json"],
    },
    Examples {
        path: "title show",
        lines: &["cellgov title show NPUA80001"],
    },
    Examples {
        path: "title verify",
        lines: &[
            "cellgov title verify NPUA80001",
            "cellgov title verify NPUA80068 --ver 1.02",
        ],
    },
    Examples {
        path: "title uninstall",
        lines: &[
            "cellgov title uninstall NPUA80001 --all --dry-run",
            "cellgov title uninstall NPUA80068 --ver 1.02",
        ],
    },
    Examples {
        path: "keys show",
        lines: &["cellgov keys show"],
    },
    Examples {
        path: "keys import",
        lines: &[
            "cellgov keys import dumps/keys/",
            "cellgov keys import dumps/keys/keys.toml --replace",
        ],
    },
    Examples {
        path: "keys remove",
        lines: &["cellgov keys remove"],
    },
    Examples {
        path: "self decrypt",
        lines: &["cellgov self decrypt vfs/dev_flash/sys/external/liblv2.sprx --output liblv2.elf"],
    },
    Examples {
        path: "boot run",
        lines: &[
            "cellgov boot run --title flow --fw 4.93",
            "cellgov boot run --title sshd --fw 4.93 --max-steps 200000 --prescan",
            "cellgov boot run --title wipeout --fw 4.93 --trace --save-state-trace wipeout.state",
        ],
    },
    Examples {
        path: "boot bench",
        lines: &[
            "cellgov boot bench --title flow --fw 4.93",
            "cellgov boot bench --title wipeout --fw 4.93 --runs 5 --no-anchor-check",
            "cellgov boot bench --all --runs 1",
        ],
    },
    Examples {
        path: "boot bench-once",
        lines: &["cellgov boot bench-once --title flow --fw 4.93 --max-steps 50000"],
    },
    Examples {
        path: "log share",
        lines: &[
            "cellgov log share --output boot.tar.gz",
            "cellgov log share 20261225T120626.345Z-TEST00000-fw4.93-p4242 --output boot.tar.gz",
        ],
    },
    Examples {
        path: "diff compare",
        lines: &[
            "cellgov diff compare fairness",
            "cellgov diff compare fairness --save-baseline fairness.baseline.json",
            "cellgov diff compare fairness --against-baseline fairness.baseline.json --mode strict",
        ],
    },
    Examples {
        path: "diff observations",
        lines: &["cellgov diff observations cellgov.json rpcs3.json"],
    },
    Examples {
        path: "diff diverge",
        lines: &["cellgov diff diverge cellgov.state rpcs3.state"],
    },
    Examples {
        path: "diff zoom",
        lines: &["cellgov diff zoom cellgov.zoom.state rpcs3.zoom.state 0x1f4"],
    },
    Examples {
        path: "explore",
        lines: &[
            "cellgov explore fairness",
            "cellgov explore dma --format json",
        ],
    },
    Examples {
        path: "explore micro",
        lines: &[
            "cellgov explore micro barrier_wakeup",
            "cellgov explore micro mailbox_roundtrip --observations-dir observations/",
        ],
    },
    Examples {
        path: "explore title",
        lines: &[
            "cellgov explore title --title flow --fw 1.50",
            "cellgov explore title --title sshd --fw 4.93 --start-step 20000",
            "cellgov explore title --title wipeout --fw 4.93 --max-schedules 32 --format json",
        ],
    },
    Examples {
        path: "scenario list",
        lines: &["cellgov scenario list"],
    },
    Examples {
        path: "scenario run",
        lines: &["cellgov scenario run fairness"],
    },
    Examples {
        path: "scenario dump",
        lines: &["cellgov scenario dump dma"],
    },
    Examples {
        path: "ps3 status",
        lines: &[
            "cellgov ps3 status --host 192.0.2.2 --profile my-console --model CECH-2001A --cfw EvilNAT --debugger none",
        ],
    },
    Examples {
        path: "ps3 deploy",
        lines: &[
            "cellgov ps3 deploy --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml",
        ],
    },
    Examples {
        path: "ps3 run",
        lines: &[
            "cellgov ps3 run --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml",
        ],
    },
    Examples {
        path: "ps3 fetch",
        lines: &[
            "cellgov ps3 fetch --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml --out frame.bin",
        ],
    },
    Examples {
        path: "ps3 cleanup",
        lines: &[
            "cellgov ps3 cleanup --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml",
        ],
    },
    Examples {
        path: "ps3 capture",
        lines: &[
            "cellgov ps3 capture --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml --harness-revision 0123abcd",
        ],
    },
    Examples {
        path: "ps3 convert",
        lines: &[
            "cellgov ps3 convert --frame frame.bin --manifest my_probe/manifest.toml --profile my-console",
        ],
    },
    Examples {
        path: "ps3 unlock",
        lines: &["cellgov ps3 unlock --host 192.0.2.2"],
    },
    Examples {
        path: "ps3 peek",
        lines: &[
            "cellgov ps3 peek --space lv1 --width 1 --address 0x374000 --out gate.tsv",
        ],
    },
    Examples {
        path: "dev ref lv1 list",
        lines: &["cellgov dev ref lv1 list --fw 4.93 --state answered", "cellgov dev ref lv1 list --repository"],
    },
    Examples {
        path: "dev ref lv1 show",
        lines: &["cellgov dev ref lv1 show allocate_memory", "cellgov dev ref lv1 show --repository be.0.clock"],
    },
    Examples {
        path: "dev ref lv1 find",
        lines: &["cellgov dev ref lv1 find 0x27fee4 --fw 3.21"],
    },
    Examples {
        path: "dev ref lv2 list",
        lines: &["cellgov dev ref lv2 list --fw 4.93 --fidelity modeled", "cellgov dev ref lv2 list --firmware", "cellgov dev ref lv2 list --pups"],
    },
    Examples {
        path: "dev ref lv2 show",
        lines: &["cellgov dev ref lv2 show sys_process_getpid", "cellgov dev ref lv2 show 1 --format json"],
    },
    Examples {
        path: "dev ref lv2 find",
        lines: &["cellgov dev ref lv2 find process --fw 4.93"],
    },
    Examples {
        path: "dev ref facts list",
        lines: &["cellgov dev ref facts list --tag unit:ppu --image lv1 --fw 4.93"],
    },
    Examples {
        path: "dev ref facts show",
        lines: &["cellgov dev ref facts show hw.ppu.kernel_partition.1 --all"],
    },
    Examples {
        path: "dev ref facts find",
        lines: &["cellgov dev ref facts find 0x2c47a4", "cellgov dev ref facts find 0x2c47ac-0x2c47bc"],
    },
    Examples {
        path: "dev ref facts add",
        lines: &[
            "cellgov dev ref facts add lv1.area.call.check_order --text-file text.txt --evidence disasm --fw 4.93 --image lv1 --address 0x2ea35c --cite-file sources.txt --tag image:lv1",
            "cellgov dev ref facts add hw.area.unread_value --text-file text.txt --evidence capture --stated",
        ],
    },
    Examples {
        path: "dev ref facts edit",
        lines: &[
            "cellgov dev ref facts edit lv1.area.call.check_order --text-file text.txt",
            "cellgov dev ref facts edit lv1.area.call.check_order --cite-file sources.txt --remove-tag unit:ppu",
        ],
    },
    Examples {
        path: "dev ref facts withdraw",
        lines: &["cellgov dev ref facts withdraw lv1.area.call.check_order --replaced-by lv1.area.call.check_order_2"],
    },
    Examples {
        path: "dev ref facts tag add",
        lines: &["cellgov dev ref facts tag add topic:lv1.area --description-file description.txt"],
    },
    Examples {
        path: "dev ref facts check",
        lines: &["cellgov dev ref facts check"],
    },
    Examples {
        path: "dev ref sql",
        lines: &["cellgov dev ref sql SELECT fw FROM firmware ORDER BY fw"],
    },
    Examples {
        path: "dev disasm",
        lines: &[
            "cellgov dev disasm vfs/dev_hdd0/game/NPUA80001/USRDIR/EBOOT.BIN --vaddr 0x10381ce8",
            "cellgov dev disasm dumps/flow.elf --vaddr 0x10000 --count 64 --symbolize",
        ],
    },
    Examples {
        path: "dev spu-disasm",
        lines: &[
            "cellgov dev spu-disasm dumps/EBOOT.BIN",
            "cellgov dev spu-disasm dumps/EBOOT.BIN --image 3 --count 64",
            "cellgov dev spu-disasm dumps/job.bin --raw --skip 30 --base 4000",
        ],
    },
    Examples {
        path: "dev spu-census",
        lines: &[
            "cellgov dev spu-census --all",
            "cellgov dev spu-census --title flow --format json",
        ],
    },
    Examples {
        path: "dev ppu-census",
        lines: &[
            "cellgov dev ppu-census --all",
            "cellgov dev ppu-census --title flow --format json",
        ],
    },
    Examples {
        path: "dev ppu-coverage-gen",
        lines: &["cellgov dev ppu-coverage-gen"],
    },
    Examples {
        path: "dev prx-imports",
        lines: &[
            "cellgov dev prx-imports vfs/dev_flash/sys/external/libsysmodule.sprx",
            "cellgov dev prx-imports dumps/EBOOT.BIN --module cellGcmSys",
        ],
    },
    Examples {
        path: "dev funcs",
        lines: &[
            "cellgov dev funcs vfs/dev_flash/sys/external/liblv2.sprx",
            "cellgov dev funcs dumps/EBOOT.BIN --json",
        ],
    },
    Examples {
        path: "dev lv2-discover",
        lines: &[
            "cellgov dev lv2-discover ../cellgov-output/lv2_kernel-3.55.elf",
            "cellgov dev lv2-discover ../cellgov-output/lv2_kernel-3.55.elf --format json",
        ],
    },
    Examples {
        path: "dev lv2-census",
        lines: &[
            "cellgov dev lv2-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192",
            "cellgov dev lv2-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192 --replace-version",
        ],
    },
    Examples {
        path: "dev hypercall-census",
        lines: &[
            "cellgov dev hypercall-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192",
            "cellgov dev hypercall-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192 --output-dir ../hypercall-census",
        ],
    },
    Examples {
        path: "dev repository-census",
        lines: &[
            "cellgov dev repository-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192",
            "cellgov dev repository-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192 --output-dir ../repository-census --max-steps 200000",
            "cellgov dev repository-census vfs/firmware/4.93/core_os/lv2_kernel.self --fw 4.93 --pup-sha256 158471fd834f8ea8036136b6aab43cd86c7ba73d79ca30e0af3c0fe0001cf365 --output-dir ../repository-census --dev-flash vfs/firmware/4.93/dev_flash --empty-dev-flash2 --dev-flash3 --dev-hdd0 vfs/dev_hdd0",
        ],
    },
    #[cfg(feature = "decrypt")]
    Examples {
        path: "dev lv2-extract",
        lines: &[
            "cellgov dev lv2-extract --fw 4.93 --output-dir ../cellgov-output",
            "cellgov dev lv2-extract --output-dir ../cellgov-output --format json",
        ],
    },
    #[cfg(feature = "decrypt")]
    Examples {
        path: "dev caller-census",
        lines: &[
            "cellgov dev caller-census --fw 4.93 --output-dir ../caller-census",
            "cellgov dev caller-census --all --output-dir docs/reference/lv2",
        ],
    },
    Examples {
        path: "dev rpcs3-attribute",
        lines: &[
            "cellgov dev rpcs3-attribute --trace hle.trace --addr 0x10000000 --len 0x40",
            "cellgov dev rpcs3-attribute --trace hle.trace --ranked",
        ],
    },
    Examples {
        path: "dev fixture-gen",
        lines: &[
            "cellgov dev fixture-gen --manifest title_manifests/NPUA80001.toml --cellgov cellgov.json \
             --rpcs3 rpcs3.json --fw 4.93 --game-ver base",
        ],
    },
    Examples {
        path: "dev titles-gen",
        lines: &["cellgov dev titles-gen"],
    },
    Examples {
        path: "dev cli-gen",
        lines: &["cellgov dev cli-gen"],
    },
    Examples {
        path: "dev workspace-gen",
        lines: &["cellgov dev workspace-gen"],
    },
    Examples {
        path: "dev relations-gen",
        lines: &["cellgov dev relations-gen"],
    },
    Examples {
        path: "dev relations-check",
        lines: &["cellgov dev relations-check fused_results.json"],
    },
    Examples {
        path: "dev completions",
        lines: &[
            "cellgov dev completions bash",
            "cellgov dev completions pwsh",
        ],
    },
    Examples {
        path: "dev gen-manifest",
        lines: &[
            "cellgov dev gen-manifest --title-id NPUA80001",
            "cellgov dev gen-manifest --firmware 4.93",
            "cellgov dev gen-manifest --record \
             vfs/.cellgov/installs/titles/NPUA80001/base.install.toml --force",
        ],
    },
    Examples {
        path: "dev record-anchors",
        lines: &[
            "cellgov dev record-anchors --title flow",
            "cellgov dev record-anchors --all --fw 4.93",
        ],
    },
    Examples {
        path: "dev oracle-gap",
        lines: &["cellgov dev oracle-gap"],
    },
    Examples {
        path: "dev fuzz ppu-instruction",
        lines: &[
            "cellgov dev fuzz ppu-instruction --seed 7 --count 1000",
            "cellgov dev fuzz ppu-instruction --quiet --progress --count 100",
            "cellgov dev fuzz ppu-instruction --seed 7 --count 1000 --reduction on-finding",
        ],
    },
    Examples {
        path: "dev fuzz ppu-sequence",
        lines: &["cellgov dev fuzz ppu-sequence --seed 7 --count 100 --sequence-words 16"],
    },
    Examples {
        path: "dev fuzz spu-instruction",
        lines: &["cellgov dev fuzz spu-instruction --seed 7 --count 1000"],
    },
    Examples {
        path: "dev fuzz spu-sequence",
        lines: &["cellgov dev fuzz spu-sequence --seed 7 --count 100 --sequence-words 16"],
    },
    Examples {
        path: "dev fuzz semantic",
        lines: &["cellgov dev fuzz semantic both"],
    },
    Examples {
        path: "dev fuzz raw",
        lines: &[
            "cellgov dev fuzz raw ppu --count 65536 --output ppu-bounded.json",
            "cellgov dev fuzz raw spu --full --shard 0 --shards 16 --output spu-shard0.json",
        ],
    },
    Examples {
        path: "dev fuzz census",
        lines: &[
            "cellgov dev fuzz census --start 0x7c000000 --count 1048576 --output census-bounded.json",
            "cellgov dev fuzz census --full --shard 0 --shards 16 --output census-shard0.json",
        ],
    },
    Examples {
        path: "dev fuzz census-merge",
        lines: &[
            "cellgov dev fuzz census-merge census-shard0.json census-shard1.json --output census.json",
            "cellgov dev fuzz census-merge --full census-shard*.json --output census.json",
        ],
    },
    Examples {
        path: "dev fuzz replay",
        lines: &[
            "cellgov dev fuzz replay --artifact target/fuzz-findings/finding.json",
            "cellgov dev fuzz replay --artifact target/fuzz-findings/finding.json --reduced",
        ],
    },
    Examples {
        path: "dev fuzz evaluate",
        lines: &[
            "cellgov dev fuzz evaluate ppu-instruction --trials 30 --cases 1000 --output target/fuzz-evaluation/ppu-instruction.json",
            "cellgov dev fuzz evaluate spu-sequence --trials 30 --cases 200 --sequence-words 16 --output candidate.json --baseline baseline.json",
        ],
    },
    Examples {
        path: "dev fuzz compare",
        lines: &["cellgov dev fuzz compare --baseline baseline.json --candidate candidate.json"],
    },
    Examples {
        path: "dev fuzz smoke",
        lines: &[
            "cellgov dev fuzz smoke --regressions crates/cellgov_fuzz/regressions",
            "cellgov dev fuzz smoke --artifacts-dir target/fuzz-smoke/release --regressions crates/cellgov_fuzz/regressions",
            "cellgov dev fuzz smoke --regressions crates/cellgov_fuzz/regressions --spu-references crates/cellgov_fuzz/tests/fixtures/spu_reference",
        ],
    },
    Examples {
        path: "dev fuzz promote",
        lines: &[
            "cellgov dev fuzz promote --artifact target/fuzz-smoke/ppu-instruction-raw-words-3-0.json --regressions crates/cellgov_fuzz/regressions --name ppu-sthu-ra-zero --summary sthu-with-RA=0-trips-the-invalid-form-invariant --profile debug",
        ],
    },
    Examples {
        path: "dev fuzz spu-reference",
        lines: &["cellgov dev fuzz spu-reference crates/cellgov_fuzz/tests/fixtures/spu_reference"],
    },
    Examples {
        path: "dev ppu-trace-replay",
        lines: &[
            "cellgov dev ppu-trace-replay target/ppu_trace.bin --references crates/cellgov_fuzz/tests/fixtures/ppu_reference",
            "cellgov dev ppu-trace-replay target/ppu_trace.bin --skip-context-dependent --format json",
        ],
    },
    Examples {
        path: "dev fuzz ppu-reference",
        lines: &["cellgov dev fuzz ppu-reference crates/cellgov_fuzz/tests/fixtures/ppu_reference"],
    },
    Examples {
        path: "dev fuzz spu-documented",
        lines: &["cellgov dev fuzz spu-documented --output target/spu_documented.jsonl"],
    },
];

/// Finds the help examples for the space-separated command path below `cellgov`.
/// An empty path selects the root command.
///
/// # Panics
///
/// Debug builds panic when [`EXAMPLES`] contains:
///
/// - More than one entry for `path`.
/// - An entry for `path` whose list is empty or contains a blank line.
pub(crate) fn lines_for(path: &str) -> Option<&'static [&'static str]> {
    let mut hits = EXAMPLES.iter().filter(|e| e.path == path);
    let first = hits.next()?;
    debug_assert!(
        hits.next().is_none(),
        "EXAMPLES holds a second entry for {path:?} that no lookup reaches"
    );
    debug_assert!(
        !first.lines.is_empty() && first.lines.iter().all(|l| !l.trim().is_empty()),
        "EXAMPLES entry {path:?} holds nothing to show"
    );
    Some(first.lines)
}

/// The examples block as help text: a heading and one indented line per
/// invocation.
///
/// The block ends with no trailing newline. Clap's `{before-help}` slot
/// supplies the blank line that follows.
pub(crate) fn block(lines: &[&str]) -> String {
    let mut out = String::from("Examples:");
    for line in lines {
        out.push_str("\n  ");
        out.push_str(line);
    }
    out
}
