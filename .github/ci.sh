#!/usr/bin/env bash
# Shared command groups for GitHub Actions and the local pre-push gate.
#
# Each command prints `ci.sh: <group>/<command> <seconds>s`, and each
# group prints `ci.sh: <group> <seconds>s`. Under GitHub Actions the same
# lines go to the step summary.
#
# The workflow and a local run differ only in:
# - CARGO_PROFILE_DEV_DEBUG=0 in the workflow, and CARGO_INCREMENTAL=0,
#   which Swatinem/rust-cache sets in the jobs that use it; neither
#   changes a check;
# - the toolchain each job installs;
# - the test runner of the blocking test legs (see test_suite);
# - `rustdoc --check` in the pre-push gate (see rustdoc_lint);
# - the microtests group, which the pre-push gate runs in a Linux
#   container with 4 CPUs and at most 4 boots at once, on the host's
#   version of MICROTESTS_TOOLCHAIN (see push_microtests).

set -euo pipefail

. .github/ci.env
. "$(dirname "${BASH_SOURCE[0]}")/ci-common.sh"
external_data_features=${EXTERNAL_DATA_FEATURES//[[:space:]]/}
test -n "$external_data_features"

summary() {
    if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
        printf '%s\n' "$1" >>"$GITHUB_STEP_SUMMARY"
    fi
}

group_line() {
    echo "ci.sh: $group $((SECONDS - group_start))s$1"
    summary "| **$group** | **$((SECONDS - group_start))** | $2 |"
}

# timed <label> <command...>: runs one command and prints its wall time.
# A failure also prints the group line and exits with the command's
# status; in a side_by_side lane, side_by_side prints a failure's group
# line. CELLGOV_TIMING_RECORD=<file> appends one tab-separated row per
# command: `<group>/<label>`, seconds, exit status, and the command with
# each argument quoted as `printf %q` does, so the shell reads it back.
# A function runs in a subshell with `set -e` on, so it stops at its
# first failed command; it cannot set the caller's variables.
# Under GitHub Actions the command's output goes in a collapsed
# `<group>/<label>` section that closes before the timing line, and a
# failure also prints an `::error::` line that names the command.
# A `<group>/<label> started` line and a "started" step-summary row come
# first, so a job killed by its timeout still names the command. On
# SIGINT or SIGTERM the command's lines end it as `killed` with its time.
timed() {
    local label=$1 start=$SECONDS status
    shift
    echo "ci.sh: $group/$label started"
    timed_summary_size=0
    if [ -n "${GITHUB_STEP_SUMMARY:-}" ] && [ -f "$GITHUB_STEP_SUMMARY" ]; then
        timed_summary_size=$(wc -c <"$GITHUB_STEP_SUMMARY")
    fi
    summary "| \`$group/$label\` | started | |"
    if [ -n "${GITHUB_ACTIONS:-}" ]; then
        echo "::group::$group/$label"
    fi
    # Bash runs a trap once the running command has ended, here when the
    # signal that cancels the job has ended it too.
    trap 'timed_end 130 killed "$@"' INT
    trap 'timed_end 143 killed "$@"' TERM
    # The subshell keeps `set -e` on inside a function: on the left of
    # `||` bash would turn it off for every command in the function.
    set +e
    (
        set -e
        "$@"
    )
    status=$?
    set -e
    timed_end "$status" failed "$@"
}

# timed_end <status> <failed|killed> <command...>: ends the command that
# `timed` started. It reads `timed`'s label and start, and replaces the
# command's "started" row of the step summary with its final row.
timed_end() {
    local status=$1 outcome=$2 note="" message command
    shift 2
    trap - INT TERM
    if [ "$outcome" = killed ]; then
        note=", killed"
    fi
    if [ -n "${GITHUB_ACTIONS:-}" ]; then
        echo "::endgroup::"
    fi
    if [ "$status" -eq 0 ]; then
        echo "ci.sh: $group/$label $((SECONDS - start))s"
    else
        echo "ci.sh: $group/$label $((SECONDS - start))s (exit $status$note)"
        if [ -n "${GITHUB_ACTIONS:-}" ]; then
            # A workflow command's message escapes %, CR and LF.
            message="ci.sh: $group/$label $outcome (exit $status): $*"
            message=${message//%/%25}
            message=${message//$'\r'/%0D}
            message=${message//$'\n'/%0A}
            echo "::error::$message"
        fi
    fi
    if [ -n "${CELLGOV_TIMING_RECORD:-}" ]; then
        printf -v command '%q ' "$@"
        printf '%s\t%s\t%s\t%s\n' "$group/$label" "$((SECONDS - start))" "$status" "${command% }" >>"$CELLGOV_TIMING_RECORD"
    fi
    if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
        truncate -s "$timed_summary_size" "$GITHUB_STEP_SUMMARY"
    fi
    summary "| \`$group/$label\` | $((SECONDS - start)) | $status |"
    if [ "$status" -ne 0 ]; then
        # In a side_by_side lane, side_by_side prints a failed group's line.
        if [ "$outcome" = killed ] || [ -z "${in_lane:-}" ]; then
            group_line " ($outcome)" "$status"
        fi
        exit "$status"
    fi
}

# run_group <name> <function> [args...]: runs one command group under a
# timing table. Keep <function> out of `||` and `if`: there, bash disables
# `set -e` for every command inside it.
run_group() {
    group=$1
    shift
    group_start=$SECONDS
    summary ""
    summary "| \`ci.sh\` command | seconds | exit |"
    summary "|---|---|---|"
    "$@"
    group_line "" 0
}

# Clippy's `-- -D warnings` denies rustc's warnings as well as its own,
# so lint sets no RUSTFLAGS. An export here would deny warnings in every
# later group of `ci.sh full`, and the workflow's test job denies none.
lint() {
    timed fmt cargo fmt --check
    timed clippy cargo clippy --workspace --all-targets --locked -- -D warnings
    timed clippy-external-data cargo clippy --workspace --all-targets --locked --features "$external_data_features" -- -D warnings
    timed clippy-compare-no-default cargo clippy -p cellgov_compare --all-targets --locked --no-default-features -- -D warnings
    rustdoc_lint doc
    rustdoc_lint doc-external-data --features "$external_data_features"
}

# rustdoc_lint <label> [cargo doc args...]: the workspace rustdoc lints.
# CELLGOV_RUSTDOC_CHECK=1 runs them through `rustdoc --check`: the same
# lint passes with no HTML. The HTML build costs 21 s of one core per
# crate on average and 72 s at most (one workstation, 2026-12-17), to
# merge the search index. RUSTC_BOOTSTRAP=1 enables
# the unstable `--check` for this command only, in a target dir of its own.
# A toolchain that refuses the flag fails the command; rustdoc_check_probe
# fails the gate when the flag is accepted but the lints no longer run.
rustdoc_lint() {
    local label=$1
    shift
    if [ "${CELLGOV_RUSTDOC_CHECK:-0}" = 1 ]; then
        if [ -z "${rustdoc_check_probed:-}" ]; then
            timed rustdoc-check-probe rustdoc_check_probe
            rustdoc_check_probed=1
        fi
        timed "$label" env RUSTC_BOOTSTRAP=1 RUSTDOCFLAGS='-D warnings -Z unstable-options --check' \
            CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}/rustdoc-check" \
            cargo doc --workspace --no-deps --document-private-items --locked "$@"
    else
        timed "$label" env RUSTDOCFLAGS='-D warnings' \
            cargo doc --workspace --no-deps --document-private-items --locked "$@"
    fi
}

# rustdoc_check_probe: documents a seeded crate with one unresolved
# intra-doc link and one undocumented item through `rustdoc --check`,
# and fails unless rustdoc denies both.
rustdoc_check_probe() {
    local dir=${CARGO_TARGET_DIR:-target}/rustdoc-check/probe out
    rm -rf "$dir"
    mkdir -p "$dir"
    printf '%s\n' '//! Links to [`NoSuchItem`].' 'pub fn undocumented() {}' >"$dir/probe.rs"
    if out=$(env RUSTC_BOOTSTRAP=1 "${RUSTDOC:-rustdoc}" -Z unstable-options --check \
        -D warnings -D missing_docs --crate-type lib --crate-name probe \
        -o "$dir/out" "$dir/probe.rs" 2>&1); then
        echo "ci.sh: rustdoc --check passed a crate with two seeded lint errors" >&2
        return 1
    fi
    printf '%s\n' "$out" | grep -q 'unresolved link to `NoSuchItem`' ||
        { printf '%s\n' "$out" >&2; echo "ci.sh: rustdoc --check reported no broken intra-doc link" >&2; return 1; }
    printf '%s\n' "$out" | grep -q 'missing documentation for a function' ||
        { printf '%s\n' "$out" >&2; echo "ci.sh: rustdoc --check reported no missing doc" >&2; return 1; }
}

# The test groups. Each distinct feature and package selection recompiles
# the crates whose features change, so each group runs where it costs least:
#
#   check-external-data  the workspace build check with the external-data
#               features; the debug legs run it before their tests
#   test        both platforms: the debug workspace tests, and the
#               release workspace tests with `cellgov_cli/decrypt`; each
#               half builds its tests first, on a line of its own
#   build       the test builds of both halves, with `--no-run`; the
#               beta leg's step before `test`
#   build-debug, build-release
#               the test build of one half; the step before its leg's
#               tests, so a compile error fails a build step
#   test-debug  the first half of `test` (debug tests, doctests); the
#               blocking job's debug leg
#   test-release the second half of `test` (release tests with
#               `cellgov_cli/decrypt`); the blocking job's release leg
#   skipped-debug, skipped-release
#               the tests that one half skips, with the reason for each
#               from .github/ignored-tests.txt; the step after its tests
#   test-linux  the Linux stable leg: tests with no platform dependence
#   bench-build the Linux stable leg: builds the bench targets with
#               `--no-run`
#   local       the pre-push gate only: the decrypt-off release tests and
#               the decrypt-on debug tests of the two crates that declare
#               the feature, so every pairing of profile and `decrypt`
#               runs before a push. Plain `cargo test` runs a binary's
#               tests as threads of one process, so a race over
#               process-global state stays visible.
#
# CELLGOV_TEST_RUNNER=nextest runs the workspace tests through the `ci`
# and `ci-release` profiles of .config/nextest.toml, with a per-test
# timeout. nextest runs no doctests, so `cargo test --doc` runs them.
test_suite() {
    build_debug_half
    test_debug_half
    build_release_half
    test_release_half
}

# The test targets of each half, built with `--no-run` and the same
# arguments as the run, so the run finds them built and its line times
# only the tests. The doctests still compile inside `test-doc`: rustdoc
# builds them only when it runs them.
build_debug_half() {
    if [ "${CELLGOV_TEST_RUNNER:-cargo}" = nextest ]; then
        timed build-debug cargo nextest run --workspace --locked --profile ci --no-run
    else
        timed build-debug cargo test --workspace --locked --no-run
    fi
}

build_release_half() {
    if [ "${CELLGOV_TEST_RUNNER:-cargo}" = nextest ]; then
        timed build-release-decrypt cargo nextest run --workspace --release --locked \
            --features cellgov_cli/decrypt --profile ci-release --no-run
    else
        timed build-release-decrypt cargo test --workspace --release --locked --features cellgov_cli/decrypt --no-run
    fi
}

build_suite() {
    build_debug_half
    build_release_half
}

# The two halves of test_suite. The blocking test job runs them as two
# legs per runner: each half builds every workspace crate cold in its own
# profile, and the two in series passed the 40-minute timeout on Windows.
test_debug_half() {
    if [ "${CELLGOV_TEST_RUNNER:-cargo}" = nextest ]; then
        timed test-debug cargo nextest run --workspace --locked --profile ci
        timed test-doc cargo test --quiet --workspace --locked --doc
    else
        timed test-debug cargo test --quiet --workspace --locked
    fi
}

test_release_half() {
    if [ "${CELLGOV_TEST_RUNNER:-cargo}" = nextest ]; then
        timed test-release-decrypt cargo nextest run --workspace --release --locked \
            --features cellgov_cli/decrypt --profile ci-release
    else
        timed test-release-decrypt cargo test --quiet --workspace --release --locked --features cellgov_cli/decrypt
    fi
}

# skipped_half <half>: lists the tests that the half's nextest run skips
# in target/nextest/<profile>/skipped.txt, which the workflow uploads,
# and prints the count of each reason with where those tests run. Every
# skipped test is an ignored one, since no profile sets a default filter.
skipped_half() {
    local half=$1 profile dir
    local -a args
    case $half in
        debug) profile=ci args=(--profile ci) ;;
        release) profile=ci-release args=(--release --features cellgov_cli/decrypt --profile ci-release) ;;
    esac
    dir=${CARGO_TARGET_DIR:-target}/nextest/$profile
    mkdir -p "$dir"
    timed "list-$half" list_ignored "$dir/skipped.txt" "${args[@]}"
    timed "reasons-$half" skipped_reasons "$half" "$dir/skipped.txt"
}

# list_ignored <file> <nextest args...>: the ignored tests of the
# workspace as `<binary-id> <test>` lines, sorted. The arguments match the
# half's build, so the listing builds nothing.
list_ignored() {
    local file=$1
    shift
    cargo nextest list --workspace --locked "$@" --run-ignored only -T oneline |
        tr -d '\r' | LC_ALL=C sort >"$file"
}

# skipped_reasons <half> <list>: prints the count of each reason that
# .github/ignored-tests.txt gives the half's skipped tests, and fails
# when that file and <list> name different tests or the file names a
# reason this function does not know.
skipped_reasons() {
    local half=$1 list=$2 recorded count reason where status=0 line
    recorded=$(tr -d '\r' <.github/ignored-tests.txt |
        awk -v half="$half" '!/^#/ && NF && !(half == "release" && $1 == "release-leg")')
    while read -r count reason; do
        case $reason in
            sweeps) where="the scheduled sweeps workflow runs them" ;;
            fuzz) where="the scheduled fuzz workflow runs them" ;;
            microtests) where="the microtests job runs them" ;;
            installed-titles) where="the operator's data run runs them" ;;
            release-leg) where="the release leg runs them" ;;
            by-hand) where="no workflow runs them" ;;
            *) where="an unknown reason"; status=1 ;;
        esac
        echo "ci.sh: $group: $count skipped ($reason): $where"
        summary "| $count skipped ($reason): $where | | |"
    done < <(awk '{ print $1 }' <<<"$recorded" | LC_ALL=C sort | uniq -c)
    echo "ci.sh: $group: $(wc -l <"$list") skipped in all, listed in $list"
    while read -r line; do
        echo "ci.sh: $group: skipped, not in .github/ignored-tests.txt: $line" >&2
        status=1
    done < <(cut -d' ' -f2- <<<"$recorded" | LC_ALL=C sort | LC_ALL=C comm -23 "$list" -)
    while read -r line; do
        echo "ci.sh: $group: in .github/ignored-tests.txt, not skipped: $line" >&2
        status=1
    done < <(cut -d' ' -f2- <<<"$recorded" | LC_ALL=C sort | LC_ALL=C comm -13 "$list" -)
    return "$status"
}

test_linux() {
    timed test-compare-no-default cargo test --quiet -p cellgov_compare --locked --no-default-features
    # The microtest post-link patcher tests. -B keeps __pycache__ out of
    # the tree.
    timed patch-toc python3 -B -m unittest discover -s tests/micro/support/common -p 'test_*.py'
}

# The build-only commands run as groups of their own, so the workflow
# runs each as a `repository <group>` step, and ci_verdict.sh classes
# its failure `compile/lint`.
check_external_data() {
    timed check-external-data cargo check --workspace --all-targets --locked --features "$external_data_features"
}

bench_build() {
    timed bench-build cargo bench --workspace --no-run --benches --locked
}

test_local() {
    timed test-release cargo test --quiet --workspace --release --locked
    timed test-decrypt-debug cargo test --quiet -p cellgov_cli -p cellgov_install --locked --features cellgov_cli/decrypt
}

# The operator's per-branch gate, local only: `gate-tests` is the
# compiled-output checkpoint, `gate-docs` the closing proof when only
# comments and prose changed since it, and `gate-full` both.
#
# - The gate and the operator's interactive builds use separate target
#   dirs, so neither invalidates the other.
# - The debug lane links with rust-lld and no debuginfo. After a
#   `cellgov_core` edit its test builds link in 12 s, against 136 s with
#   link.exe and full debuginfo. The linker variable applies on MSVC only.
# - The release lane builds as the workflow does, with incremental
#   compilation off. Incremental compilation changes which allocations
#   LLVM removes, and `allocation_counts` reads them.
# - The two lanes build side by side. The release tail is a few crates
#   at opt-level 3 that leave most cores idle.
# - No test runs before both builds end, and the suites run one at a
#   time. Tests beside the release build stalled 20 s at 35 GB of commit
#   on a 32 GB host, and hit the per-test timeout.
# - Each lane tests the decrypt side first, the side its build ends on.
#   A switch of `decrypt` in one target dir recompiles the `cellgov`
#   binary, about 20 s in release.
gate_root=${CARGO_TARGET_DIR:-target}

gate_debug_env() {
    export CARGO_TARGET_DIR=$gate_root/gate-debug CARGO_PROFILE_DEV_DEBUG=0 \
        CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=rust-lld
}

gate_release_env() {
    export CARGO_TARGET_DIR=$gate_root/gate-release
}

gate_debug_build() {
    gate_debug_env
    timed clippy cargo clippy --workspace --all-targets --locked -- -D warnings
    timed clippy-decrypt cargo clippy --workspace --all-targets --locked --features cellgov_cli/decrypt -- -D warnings
    if [ "$gate_mode" = full ]; then
        gate_rustdoc
    fi
    if [ "$gate_mode" != docs ]; then
        timed build-debug cargo nextest run --workspace --locked --profile ci --no-run
        timed build-decrypt-debug cargo test -p cellgov_cli -p cellgov_install --locked \
            --features cellgov_cli/decrypt --no-run
    fi
}

gate_rustdoc() {
    gate_debug_env
    CELLGOV_RUSTDOC_CHECK=1 rustdoc_lint doc
    CELLGOV_RUSTDOC_CHECK=1 rustdoc_lint doc-decrypt --features cellgov_cli/decrypt
}

gate_release_build() {
    gate_release_env
    timed build-release cargo nextest run --workspace --release --locked --profile ci-release --no-run
    timed build-decrypt-release cargo test -p cellgov_cli -p cellgov_install --release --locked \
        --features cellgov_cli/decrypt --no-run
}

gate_debug_tests() {
    gate_debug_env
    timed test-decrypt-debug cargo test --quiet -p cellgov_cli -p cellgov_install --locked --features cellgov_cli/decrypt
    timed test-doc cargo test --quiet --workspace --locked --doc
    timed test-debug cargo nextest run --workspace --locked --profile ci
    # The release lane builds without `decrypt`, so only this lane's
    # listing builds nothing; `full` checks the release half too.
    skipped_half debug
}

gate_release_tests() {
    gate_release_env
    timed test-decrypt-release cargo test --quiet -p cellgov_cli -p cellgov_install --release --locked \
        --features cellgov_cli/decrypt
    timed test-release cargo nextest run --workspace --release --locked --profile ci-release
}

# side_by_side <log> <first> <second>: runs both lanes at once. When a
# lane fails, it prints the group's one "(failed)" line and exits with
# the first lane's status, or with the second's when only that lane
# failed. The second lane writes to <log>, which prints after both end.
# Only the first lane writes to the job log while both run, so each
# lane's GitHub Actions sections stay whole.
side_by_side() {
    local log=$1 first_pid second_pid status=0 second_status=0
    mkdir -p "$gate_root"
    # `in_lane` tells timed_end to leave the group's "(failed)" line to
    # this function.
    in_lane=1 "$3" >"$log" 2>&1 &
    second_pid=$!
    in_lane=1 "$2" &
    first_pid=$!
    wait "$first_pid" || status=$?
    wait "$second_pid" || second_status=$?
    [ "$status" -ne 0 ] || status=$second_status
    cat "$log"
    if [ "$status" -ne 0 ]; then
        group_line " (failed)" "$status"
        exit "$status"
    fi
}

gate() {
    timed fmt cargo fmt --check
    if [ "$gate_mode" = docs ]; then
        side_by_side "$gate_root/gate-rustdoc.log" gate_debug_build gate_rustdoc
        return
    fi
    side_by_side "$gate_root/gate-release.log" gate_debug_build gate_release_build
    (gate_debug_tests)
    (gate_release_tests)
}

# The smoke set's finding artifacts, where the workflow uploads them
# after a red test step. The set is deterministic, so this run finds
# what the failed test found. The directory starts empty: a stored
# artifact refuses a later finding with different evidence at its path.
#
# `smoke-artifacts debug` and `smoke-artifacts release` run one profile,
# the one a test leg has built; the other profile would build cold and
# can push the leg past its timeout. With no profile both run.
smoke_artifacts() {
    rm -rf target/fuzz-smoke
    case $smoke_profile in
        debug) smoke_run debug ;;
        release) smoke_run release --release --features cellgov_cli/decrypt ;;
        both)
            smoke_run debug
            smoke_run release --release --features cellgov_cli/decrypt
            ;;
    esac
}

# smoke_run <profile> [cargo flags...]: the smoke set in one profile. The
# release run turns on `decrypt`, as the release test half does, so it
# does not rebuild the CLI without that feature.
smoke_run() {
    local profile=$1 smoke_args
    shift
    smoke_set_args "target/fuzz-smoke/$profile"
    timed "fuzz-smoke-$profile" cargo run -p cellgov_cli --locked "$@" -- "${smoke_args[@]}"
}

# The MSRV build check. The workflow's msrv job and the pre-push gate run
# this group on the MSRV toolchain. Tests run on the pinned and stable
# toolchains.
check() {
    timed check cargo check --workspace --all-targets --locked
    timed check-external-data cargo check --workspace --all-targets --locked --features "$external_data_features"
}

deny() {
    timed deny cargo deny check advisories bans licenses sources
}

# toolchain <name>: fails unless `rustc` in the checkout is the
# toolchain <name>, the toolchain the workflow job names. The
# rust-toolchain.toml pin outranks the default that an install step
# sets, so a job that does not export RUSTUP_TOOLCHAIN runs the pin.
toolchain_check() {
    local name=$1 active named
    active=$(rustc --version)
    named=$(rustup run "$name" rustc --version)
    echo "ci.sh: toolchain: $active; $name is $named"
    if [ "$active" != "$named" ]; then
        echo "ci.sh: toolchain: cargo here does not run $name; set RUSTUP_TOOLCHAIN=$name on the job" >&2
        return 1
    fi
}

# toml_value <file> <table> <key>: the string that <key> holds in the
# [<table>] table of <file>. It fails unless that table assigns <key>
# exactly once. A key of the same name in another table does not count.
toml_value() {
    awk -v file="$1" -v want="[$2]" -v key="$3" '
        /^[[:space:]]*\[/ {
            table = $0
            sub(/^[[:space:]]*/, "", table)
            sub(/[[:space:]]*(#.*)?$/, "", table)
            next
        }
        table == want && $0 ~ ("^[[:space:]]*" key "[[:space:]]*=") {
            count++
            value = $0
            if (!(sub(/^[^=]*=[[:space:]]*"/, "", value) && sub(/".*$/, "", value))) value = ""
        }
        END {
            if (count != 1 || value == "") {
                printf "ci.sh: %s assigns %s in %s %d times, and one string is the rule\n", file, key, want, count > "/dev/stderr"
                exit 1
            }
            print value
        }' "$1"
}

# The pinned toolchain and the MSRV, each from its one source.
pinned_toolchain() { toml_value rust-toolchain.toml toolchain channel; }
workspace_msrv() { toml_value Cargo.toml workspace.package rust-version; }

# versions: one `name=value` line per toolchain version the workflows
# install, for $GITHUB_OUTPUT. The nightly and the microtests job's
# toolchain come from .github/ci.env.
versions() {
    local pinned msrv
    pinned=$(pinned_toolchain)
    msrv=$(workspace_msrv)
    test -n "$FUZZ_NIGHTLY"
    test -n "$MICROTESTS_TOOLCHAIN"
    printf 'pinned=%s\nmsrv=%s\nnightly=%s\nmicrotests=%s\n' \
        "$pinned" "$msrv" "$FUZZ_NIGHTLY" "$MICROTESTS_TOOLCHAIN"
}

# Runs each tests/micro/<subsystem>/<name>/build.sh in <image>, with the
# test directory at /src and tests/micro/support/common at /common. The
# ELFs go to its gitignored build/ directory, which the microtest suites
# read. The workflow's microtests job runs `micro-build` when its cache
# of those directories misses. Each log goes to
# target/micro-build/<name>.log and prints only on failure.
build_every_microtest() {
    local image=$1 root dir name built=0
    # Docker on Windows needs a drive path. MSYS_NO_PATHCONV stops Git
    # Bash from rewriting the container paths.
    root=$(pwd -W 2>/dev/null || pwd)
    mkdir -p target/micro-build
    for dir in tests/micro/*/*/; do
        name=$(basename "$dir")
        [ -f "$dir/build.sh" ] || continue
        if ! MSYS_NO_PATHCONV=1 docker run --rm \
            -v "$root/${dir%/}:/src" -v "$root/tests/micro/support/common:/common" \
            -e COMMON=/common "$image" bash /src/build.sh >"target/micro-build/$name.log" 2>&1; then
            cat "target/micro-build/$name.log"
            echo "ci.sh: ${dir}build.sh failed" >&2
            return 1
        fi
        built=$((built + 1))
    done
    echo "ci.sh: built $built microtests"
    test "$built" -gt 0
}

# The key of the built microtests: a hash over every tracked file under
# tests/micro at <rev> (default HEAD) that a build can read. The console
# captures (each test's ps3/ and peek/) and the suite files at the top
# of tests/micro are left out, so a commit that only adds a capture
# keeps the key and builds nothing. The workflow's cache and push_microtests both use it.
micro_build_key() {
    local rev=${1:-HEAD}
    git ls-tree -r "$rev" tests/micro |
        grep -v -E $'\ttests/micro/([^/]+|[^/]+/[^/]+/(ps3|peek)/.*)$' |
        sha256sum | cut -c1-40
}

micro_build() {
    local image=${MICRO_IMAGE:-ps3dev}
    timed toolchain-image docker build -q -t "$image" tests/micro/support/toolchain
    timed build-microtests build_every_microtest "$image"
}

# The targets that hold a microtest-gated test, with the features on.
# These suites need the operator's vfs/ and run only under
# `installed-firmware-tests`, which this group leaves off:
# - the spawn suite;
# - the SPURS suite;
# - the boot cases that load a firmware or read the key vault.
microtests() {
    timed test-microtests cargo nextest run --locked --profile ci-microtests \
        -p cellgov_ppu -p cellgov_spu -p cellgov_cli \
        --features cellgov_ppu/ppu-microtests,cellgov_spu/spu-microtests,cellgov_cli/microtests \
        -E "$microtest_filter | binary_id(cellgov_cli::microtests) | binary_id(cellgov_cli::lv2_call_contended_microtest)"
}

# The microtest-gated tests outside a `cellgov_cli` test target of their
# own: the PPU and SPU libraries, the SPU float-edge tests and the CLI's
# ELF explore test. `microtests` and `data_suites` both run them.
microtest_filter='package(cellgov_ppu) & kind(lib) | package(cellgov_spu) & (kind(lib) | test(/^spu_float_edges::/))'
microtest_filter+=' | binary_id(cellgov_cli::bin/cellgov) & test(=cli::scenarios::tests::explore_micro_runs_for_elf_microtests)'

# The data-feature suites, on the operator's machine: every target and
# test behind an external-data feature, through nextest's `ci-data`
# profile. The live-console suite (`runner_ps3/ps3-hardware`) stays out:
# it drives the PS3, so it runs only on the operator's request.
#
# Each run, pass or fail, appends one line to vfs/.cellgov/data-runs.tsv
# (CELLGOV_DATA_LEDGER moves it): the UTC time, the commit, the
# installed firmware and titles, and nextest's summary.
#
# `data_targets` names every `cellgov_cli` test target with
# `required-features`, and `install_data_targets` every such
# `cellgov_install` target. The testkit guard
# `data_group_targets_guard` fails when a gated target is missing from
# its list.
live_console_feature=runner_ps3/ps3-hardware
data_features=
live_console_listed=0
IFS=, read -ra listed_features <<<"$external_data_features"
for feature in "${listed_features[@]}"; do
    if [ "$feature" = "$live_console_feature" ]; then
        live_console_listed=1
    else
        data_features+=${data_features:+,}$feature
    fi
done
if [ "$live_console_listed" != 1 ]; then
    echo "ci.sh: $live_console_feature is not in EXTERNAL_DATA_FEATURES (.github/ci.env)" >&2
    exit 1
fi
data_targets="firmware_set_load lv2_census_firmware lv2_kernel_of_record repository_census_firmware hypercall_census_run_firmware region_counter_boot_firmware process_spawn_microtest microtests lv2_call_contended_microtest spurs_microtest title_witnesses obs_null_sink authority_id bench_stdout_purity system_ver_floor"
install_data_targets="npdrm_oracle_vectors parity_pkg parity_disc parity_title_digests firmware_pipeline_end_to_end parity_firmware_decrypt"

# The installed firmware count and newest version, and the installed
# title ids, from the JSON document of `cellgov status`. A title counts
# as installed when the store holds its base or an update, or when it
# ships inside the firmware. The newest version is the last one the
# document lists. A document of another format version, or a store with
# no firmware or no installed title, fails with a message and prints
# nothing.
store_summary() {
    local doc
    doc=$(cargo run -q -p cellgov_cli --locked -- status --format json --no-progress) || {
        echo "ci.sh: data: cellgov status failed" >&2
        return 1
    }
    python3 -c '
import json, sys
doc = json.loads(sys.stdin.buffer.read())
if doc.get("format_version") != 2:
    sys.exit("ci.sh: data: cellgov status wrote format_version %r; the ledger reads 2" % doc.get("format_version"))
firmware = [f["version"] for f in doc["firmware"]]
titles = [t["title_id"] for t in doc["titles"]
          if "base" in t or t["updates"] or t["ships_in_firmware"]]
if not firmware:
    sys.exit("ci.sh: data: cellgov status lists no installed firmware")
if not titles:
    sys.exit("ci.sh: data: cellgov status lists no installed title")
sys.stdout.write("firmware=%d newest=%s\ttitles=%s" % (len(firmware), firmware[-1], ",".join(titles)))
' <<<"$doc"
}

data_suites() {
    local filter target ledger log commit store status=0
    filter=$microtest_filter
    filter+=' | package(cellgov_install) & kind(lib) & test(/^sce::tests::/)'
    for target in $data_targets; do
        filter+=" | binary_id(cellgov_cli::$target)"
    done
    for target in $install_data_targets; do
        filter+=" | binary_id(cellgov_install::$target)"
    done
    ledger=${CELLGOV_DATA_LEDGER:-vfs/.cellgov/data-runs.tsv}
    log=target/nextest/ci-data.log
    mkdir -p target/nextest "$(dirname "$ledger")"
    commit=$(git rev-parse --short=12 HEAD)
    # An untracked file that is not ignored can change the build too.
    if [ -n "$(git status --porcelain --untracked-files=normal)" ]; then
        commit="$commit+dirty"
    fi
    cargo nextest run --locked --profile ci-data \
        -p cellgov_ppu -p cellgov_spu -p cellgov_cli -p cellgov_install \
        --features "$data_features" -E "$filter" 2>&1 | tee "$log" || status=$?
    store=$(store_summary) || {
        echo "ci.sh: data run not recorded in $ledger" >&2
        return 1
    }
    [ -f "$ledger" ] || printf 'utc\tcommit\tfirmware\ttitles\tnextest\n' >"$ledger"
    printf '%s\t%s\t%s\t%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$commit" "$store" \
        "$(sed -n 's/^ *Summary \[[^]]*\] *//p' "$log" | tail -1)" >>"$ledger"
    echo "ci.sh: data run recorded in $ledger"
    return "$status"
}

data() {
    timed data-suites data_suites
}

# The image the pre-push gate runs the microtests group in: the version
# of MICROTESTS_TOOLCHAIN installed on the host, with the cargo-nextest
# version of the workflow's microtests job. The tag names both versions.
# It prints the image's tag and the two versions.
microtests_image() {
    local toolchain nextest
    toolchain=$(rustup run "$MICROTESTS_TOOLCHAIN" rustc --version | cut -d' ' -f2) || return 1
    # Each workflow job that installs cargo-nextest pins the same version.
    nextest=$(sed -n 's/^ *tool: cargo-nextest@//p' .github/workflows/ci.yml | sort -u)
    # A command substitution does not inherit `set -e`, so the check returns.
    # The rust image publishes a tag per release version only.
    if ! [[ $toolchain =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || [ -z "$nextest" ] ||
        [ "$(printf '%s\n' "$nextest" | wc -l)" -ne 1 ]; then
        echo "ci.sh: $MICROTESTS_TOOLCHAIN on the host is not a release version ($toolchain), or the workflow has not one cargo-nextest version" >&2
        return 1
    fi
    rust_image "$toolchain" >/dev/null || return 1
    nextest_sha256 "$nextest" >/dev/null || return 1
    echo "cellgov-microtests:$toolchain-nextest-$nextest $toolchain $nextest"
}

# rust_image <version>: the rust image of one release version, named by
# its index digest. A version with no row fails the pre-push gate.
rust_image() {
    local digest
    # When the MSRV or the host's stable toolchain moves, add a row with
    # the digest from `docker buildx imagetools inspect rust:<version>`.
    case $1 in
        1.89.0) digest=57407b378b2b6e07b48a6135a20c87cc22ea6e249c0acf6cb1833ead3cf116e9 ;;
        1.100.1) digest=197e079cca950a0a98a9f397bc58ba4a2f5880904437a92cd43c02bf42245401 ;;
        *)
            echo "ci.sh: rust_image has no digest for rust:$1" >&2
            return 1
            ;;
    esac
    echo "rust:$1@sha256:$digest"
}

# nextest_sha256 <version>: the sha256 of the x86_64-unknown-linux-gnu
# archive of one cargo-nextest release.
nextest_sha256() {
    # When the workflow's cargo-nextest version moves, add a row from the
    # release's `.sha256` asset, listed by
    # `gh api repos/nextest-rs/nextest/releases/tags/cargo-nextest-<version>`.
    case $1 in
        0.9.146) echo 682c21b777c333e96fd532e114d3a5a894e0729ab88d94c0a9f20f8419695428 ;;
        *)
            echo "ci.sh: nextest_sha256 has no checksum for cargo-nextest $1" >&2
            return 1
            ;;
    esac
}

# The workflow's microtests job, for the pre-push gate, on the commit's
# files in the current directory.
#
# - `git clean -fdx` deletes the built ELFs. A tar of them in
#   $CARGO_TARGET_DIR/micro-build, named by micro_build_key, restores
#   them, as the workflow's cache under the same key does. A miss runs
#   `micro-build` and saves the tar.
# - The suites run on Linux, as in the workflow. A Windows boot runs about
#   2.5 times slower than one on the runner, and the boot-suite walks
#   then pass their budget.
# - The container gets the runner's 4 CPUs. At most 4 boots run at once,
#   as the runner's 4 CPUs allow. Docker's VM can hold less memory than
#   the runner, and a Linux boot touches little of what it commits.
push_microtests() {
    local cache spec image toolchain nextest base sha archive
    cache=$CARGO_TARGET_DIR/micro-build/$(micro_build_key).tar
    if [ -f "$cache" ]; then
        timed restore-elfs tar --force-local -xf "$cache"
    else
        # A tag of its own leaves the operator's `ps3dev` image alone.
        MICRO_IMAGE=cellgov-push-micro-toolchain bash .github/ci.sh micro-build
        mkdir -p "$CARGO_TARGET_DIR/micro-build"
        rm -f "$CARGO_TARGET_DIR"/micro-build/*.tar
        timed save-elfs tar --force-local -cf "$cache" tests/micro/*/*/build
    fi
    spec=$(microtests_image)
    read -r image toolchain nextest <<<"$spec"
    base=$(rust_image "$toolchain")
    sha=$(nextest_sha256 "$nextest")
    archive=cargo-nextest-$nextest-x86_64-unknown-linux-gnu.tar.gz
    # sha256sum -c fails the build before tar unpacks a changed archive.
    printf '%s\n' "FROM $base" \
        "RUN curl -fLsS -o /tmp/$archive https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-$nextest/$archive \\" \
        " && echo '$sha  /tmp/$archive' | sha256sum -c - \\" \
        " && tar zxf /tmp/$archive -C /usr/local/cargo/bin && rm /tmp/$archive" \
        >"$CARGO_TARGET_DIR/microtests.Dockerfile"
    # A Dockerfile on stdin builds with no context.
    timed image docker build -q -t "$image" - <"$CARGO_TARGET_DIR/microtests.Dockerfile"
    timed microtests env MSYS_NO_PATHCONV=1 docker run --rm --cpus 4 \
        --mount "type=bind,source=$(pwd -W 2>/dev/null || pwd),target=/workspace" \
        --mount "type=volume,source=cellgov-cargo-registry,target=/usr/local/cargo/registry" \
        --mount "type=volume,source=cellgov-push-microtests-target,target=/target" \
        --workdir /workspace \
        --env CARGO_TARGET_DIR=/target \
        --env "RUSTUP_TOOLCHAIN=$toolchain" \
        --env CARGO_PROFILE_DEV_DEBUG=0 \
        --env CELLGOV_MICROTESTS_MAX_CONCURRENT=4 \
        "$image" bash .github/ci.sh microtests
}

# push_allocations <toolchain>: the Linux allocation gate of the
# pre-push gate, on the MSRV image. Its target dir is the Docker volume
# cellgov-push-allocations-target, kept between runs; `docker volume rm`
# of it forces a cold build. Release builds stay non-incremental, so a
# kept target dir leaves the allocations LLVM removes as a cold one does.
push_allocations() {
    local image
    image=$(rust_image "$1")
    timed allocation-counts env MSYS_NO_PATHCONV=1 docker run --rm \
        --mount "type=bind,source=$(pwd -W 2>/dev/null || pwd),target=/workspace" \
        --mount "type=volume,source=cellgov-cargo-registry,target=/usr/local/cargo/registry" \
        --mount "type=volume,source=cellgov-push-allocations-target,target=/target" \
        --workdir /workspace \
        --env CARGO_TARGET_DIR=/target \
        --env CARGO_INCREMENTAL=0 \
        --env "RUSTUP_TOOLCHAIN=$1" \
        "$image" \
        cargo test --quiet -p cellgov_core --release --locked --test allocation_counts
}

# The pre-push gate, local only, on the pushed commit: every workflow
# group plus `local`, `check` on the MSRV, and the Linux allocation gate
# in Docker. The microtests job's groups run on Linux (see
# push_microtests).
#
# - It runs in one persistent detached worktree beside the repository.
#   A forced checkout gives new mtimes to changed files only, so the
#   builds in target/push stay incremental.
# - `git clean -fdx` removes every untracked and ignored file, so no
#   operator input can satisfy a check.
# - target/push/passed records each tree that passes, with its
#   toolchains. A later push of that tree on those toolchains runs only
#   `deny`, whose advisory database changes without the tree.
push_gate_key() {
    printf '%s\n' "$1" "$(rustc --version)" "$(rustup run "$2" rustc --version)" \
        "$(cargo nextest --version | head -n 1)" \
        "$(docker image inspect "$(rust_image "$3")" --format '{{.Id}}' 2>/dev/null || true)" \
        "$(docker image inspect "$(microtests_image | cut -d' ' -f1)" --format '{{.Id}}' 2>/dev/null || true)" |
        sha256sum | cut -c1-16
}

push_gate() {
    local commit=$1 repo wt td msrv tree record docker_toolchain
    unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
    repo=$(git rev-parse --show-toplevel)
    wt=${CELLGOV_PUSH_WORKTREE:-$repo-push}
    td=$repo/target/push
    git worktree prune
    if [ -f "$wt/.git" ]; then
        git -C "$wt" checkout -q --detach --force "$commit"
        git -C "$wt" clean -q -fdx
    elif [ -e "$wt" ]; then
        # Only a linked worktree has a .git file. This check keeps the
        # clean above away from the main checkout and every other directory.
        echo "ci.sh: push-gate: $wt exists and is not a linked worktree" >&2
        return 1
    else
        git worktree add -q --detach "$wt" "$commit"
    fi
    cd "$wt"
    msrv=$(workspace_msrv)
    case "$msrv" in
        *.*.*) docker_toolchain=$msrv ;;
        *) docker_toolchain=$msrv.0 ;;
    esac
    docker info >/dev/null
    # An image with no pin fails here, before the workflow groups run.
    rust_image "$docker_toolchain" >/dev/null
    microtests_image >/dev/null
    tree=$(git rev-parse "$commit^{tree}")
    record=$td/passed/$tree-$(push_gate_key "$tree" "$msrv" "$docker_toolchain")
    # No debuginfo, as in the workflow: debug test builds link several
    # times faster.
    export CARGO_TARGET_DIR=$td CELLGOV_RUSTDOC_CHECK=1 CARGO_PROFILE_DEV_DEBUG=0
    if [ -f "$record" ]; then
        echo "ci.sh: push-gate: tree $tree passed $(cat "$record") on these toolchains; deny only"
        bash .github/ci.sh deny
        return
    fi
    bash .github/ci.sh full
    run_group microtests-linux push_microtests
    # The workflow's msrv job runs this group on the same toolchain, so a
    # missing toolchain fails here first.
    RUSTUP_TOOLCHAIN=$msrv bash .github/ci.sh check
    # Windows cannot show Linux-only allocator or filesystem behavior.
    run_group allocations-linux push_allocations "$docker_toolchain"
    # The key includes the image ids, and the runs build or pull a missing
    # image, so the key comes after the runs.
    record=$td/passed/$tree-$(push_gate_key "$tree" "$msrv" "$docker_toolchain")
    mkdir -p "$td/passed"
    echo "at $(date -u +%Y-%m-%dT%H:%M:%SZ) as $commit" >"$record"
}

# usage: prints the usage line, with every group the case below accepts.
# It reads the groups from the case's labels, so the two cannot drift. A
# label line's trailing `# args: <args>` comment names the group's
# arguments.
usage() {
    local groups
    groups=$(awk '
        $0 == "case \"${1:-full}\" in" { on = 1; next }
        on && $0 == "esac" { exit }
        on && /^    [a-z][-a-z0-9 |]*\)/ {
            label = $0
            sub(/^    /, "", label)
            sub(/\).*/, "", label)
            gsub(/ /, "", label)
            args = ""
            if (match($0, /# args: .*$/)) args = " " substr($0, RSTART + 8)
            n = split(label, names, "|")
            for (i = 1; i <= n; i++) out = out (out == "" ? "" : "|") names[i] args
        }
        END { print out }' "${BASH_SOURCE[0]}")
    if [ -z "$groups" ]; then
        echo "ci.sh: usage found no case labels in ${BASH_SOURCE[0]}" >&2
        return 2
    fi
    echo "usage: $0 {$groups}" >&2
}

case "${1:-full}" in
    lint) run_group lint lint ;;
    check) run_group check check ;;
    test) run_group test test_suite ;;
    build) run_group build build_suite ;;
    build-debug) run_group build-debug build_debug_half ;;
    build-release) run_group build-release build_release_half ;;
    test-debug) run_group test-debug test_debug_half ;;
    test-release) run_group test-release test_release_half ;;
    skipped-debug) run_group skipped-debug skipped_half debug ;;
    skipped-release) run_group skipped-release skipped_half release ;;
    test-linux) run_group test-linux test_linux ;;
    check-external-data) run_group check-external-data check_external_data ;;
    bench-build) run_group bench-build bench_build ;;
    local) run_group local test_local ;;
    smoke-artifacts) # args: [debug|release]
        smoke_profile=${2:-both}
        case $smoke_profile in
            debug | release | both) ;;
            *)
                echo "usage: $0 smoke-artifacts [debug|release]" >&2
                exit 2
                ;;
        esac
        run_group smoke-artifacts smoke_artifacts
        ;;
    deny) run_group deny deny ;;
    toolchain) toolchain_check "${2:?usage: $0 toolchain <name>}" ;; # args: <name>
    versions) versions ;;
    micro-build) run_group micro-build micro_build ;;
    micro-build-key) micro_build_key "${2:-HEAD}" ;; # args: [<rev>]
    microtests) run_group microtests microtests ;;
    data) run_group data data ;;
    push-gate) push_gate "${2:?usage: $0 push-gate <commit>}" ;; # args: <commit>
    gate-tests | gate-docs | gate-full)
        gate_mode=${1#gate-}
        run_group "$1" gate
        ;;
    # The workflow's groups but the microtests job's, plus `local`. The
    # pre-push gate adds those two on Linux (push_microtests). The test
    # group runs through nextest, as the workflow's blocking legs do, so
    # a test over the per-test budget fails here too.
    full)
        run_group lint lint
        run_group deny deny
        run_group check-external-data check_external_data
        CELLGOV_TEST_RUNNER=nextest run_group test test_suite
        run_group skipped-debug skipped_half debug
        run_group skipped-release skipped_half release
        run_group test-linux test_linux
        run_group bench-build bench_build
        run_group local test_local
        ;;
    *)
        usage
        exit 2
        ;;
esac
