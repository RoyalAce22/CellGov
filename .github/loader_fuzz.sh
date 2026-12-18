#!/usr/bin/env bash
# The cargo-fuzz jobs for the ELF, PRX and SPU image parsers:
# nightly-only, so they run on the scheduled loader-fuzz workflow and by
# hand, never in the continuous build. The bounded sample of the same property runs on
# stable inside `cargo test -p cellgov_fuzz`.

set -euo pipefail

seconds="${FUZZ_SECONDS:-900}"
timeout_s="${FUZZ_TIMEOUT:-10}"
rss_mb="${FUZZ_RSS_MB:-2048}"
toolchain="${FUZZ_TOOLCHAIN:-nightly}"
# AddressSanitizer by default; `none` trades its memory checks for
# speed. A Windows host runs the sanitized binaries only with the MSVC
# toolchain's `clang_rt.asan_dynamic-x86_64.dll` on the path.
sanitizer="${FUZZ_SANITIZER:-address}"

# The prebuilt cargo-fuzz of the workflow's install, with the sha256
# that GitHub records for the release asset.
cargo_fuzz_version=0.13.2
cargo_fuzz_sha256=b5b704018b63e0f151c17a057ac53b5111e1db545d1b9f72fee79f08a545931c

# The committed seeds start every target's input set; libFuzzer adds
# what it finds beside them, and the workflow keeps the directory
# between runs as an artifact.
seed() {
    local target=$1
    mkdir -p "fuzz/inputs/$target"
    copy_seeds "fuzz/inputs/$target"
}

# With no .bin file the glob stays unexpanded, so the run stops here and
# names the empty seed directory instead of a file called `*.bin`.
copy_seeds() {
    local seeds=(fuzz/seeds/*.bin)
    if [ ! -e "${seeds[0]}" ]; then
        echo "loader-fuzz: the seed directory fuzz/seeds is empty (no .bin file)" >&2
        return 1
    fi
    cp "${seeds[@]}" "$1/"
}

count() {
    find "fuzz/inputs/$1" -type f 2>/dev/null | wc -l | tr -d '[:space:]'
}

# The workflow's restore: the newest unexpired `loader-fuzz-inputs-<target>`
# artifact that a run on `main` saved, unpacked into the target's input
# directory. A run on any branch restores from `main` only, so inputs grown
# against a feature branch never reach `main`. A branch run still uploads
# its own artifact; no restore reads it. Having none yet is not an error;
# the seeds start the set. Needs `gh` with `actions: read` and
# GITHUB_REPOSITORY.
restore() {
    local target=$1 name="loader-fuzz-inputs-$1" branch=main run_id
    run_id=$(gh api --paginate "repos/$GITHUB_REPOSITORY/actions/artifacts?name=$name&per_page=100" \
        --jq ".artifacts[] | select((.expired | not) and .workflow_run.head_branch == \"$branch\")
            | \"\(.created_at) \(.workflow_run.id)\"" |
        sort | tail -n 1 | cut -d ' ' -f 2)
    if [ -z "$run_id" ]; then
        echo "loader-fuzz: $target: no earlier inputs artifact from $branch; the seeds start the set"
        return 0
    fi
    mkdir -p "fuzz/inputs/$target"
    gh run download "$run_id" --repo "$GITHUB_REPOSITORY" --name "$name" --dir "fuzz/inputs/$target"
    echo "loader-fuzz: $target: restored $(count "$target") inputs from run $run_id on $branch"
}

# The workflow's install: the x86_64 Linux release binary of cargo-fuzz,
# checked against its digest before it goes into cargo's bin directory.
# taiki-e/install-action does not carry the tool, and its fallback
# installs through cargo-binstall with no digest.
install() {
    local name="cargo-fuzz-$cargo_fuzz_version-x86_64-unknown-linux-musl.tar.gz" dir
    dir=$(mktemp -d)
    curl -fsSL --retry 3 -o "$dir/$name" \
        "https://github.com/rust-fuzz/cargo-fuzz/releases/download/$cargo_fuzz_version/$name"
    echo "$cargo_fuzz_sha256  $dir/$name" | sha256sum -c -
    tar -xzf "$dir/$name" -C "${CARGO_HOME:-$HOME/.cargo}/bin" cargo-fuzz
    rm -rf "$dir"
    cargo fuzz --version
}

# The fuzz targets' triple: the host of the fuzz toolchain. cargo-fuzz
# otherwise builds for the triple it was built for, and the release
# binary of the install is a musl build: musl has no address sanitizer
# and the nightly no musl std.
host() {
    rustc "+$toolchain" -vV | sed -n 's/^host: //p'
}

build() {
    cargo "+$toolchain" fuzz build --fuzz-dir fuzz --target "$(host)" -s "$sanitizer" "$@"
}

# Prints the input count before and after, so two runs in a row show
# whether the second started from the first one's grown set.
run() {
    local target=$1 status=0
    seed "$target"
    echo "loader-fuzz: $target: $(count "$target") inputs at start"
    cargo "+$toolchain" fuzz run --fuzz-dir fuzz --target "$(host)" -s "$sanitizer" "$target" "fuzz/inputs/$target" -- \
        "-max_total_time=$seconds" "-timeout=$timeout_s" "-rss_limit_mb=$rss_mb" || status=$?
    echo "loader-fuzz: $target: $(count "$target") inputs at end"
    return "$status"
}

# The workflow's minimize, between the fuzz step and the save: libFuzzer's
# merge starts a new set from the committed seeds and adds from the grown
# set only the inputs that bring new coverage. The seeds stay whatever
# they cover. The grown set is replaced only when the merge succeeds, so
# a failed merge leaves it whole for the save. Prints the count before and
# after.
minimize() {
    local target=$1 dir="fuzz/inputs/$1" merged="fuzz/inputs/$1.min"
    echo "loader-fuzz: $target: $(count "$target") inputs before minimizing"
    rm -rf "$merged"
    mkdir -p "$merged"
    copy_seeds "$merged"
    cargo "+$toolchain" fuzz run --fuzz-dir fuzz --target "$(host)" -s "$sanitizer" "$target" "$merged" "$dir" -- \
        -merge=1 "-timeout=$timeout_s" "-rss_limit_mb=$rss_mb"
    rm -rf "$dir"
    mv "$merged" "$dir"
    echo "loader-fuzz: $target: $(count "$target") inputs after minimizing"
}

# Names a run's outcome from the fuzz step's result and the files libFuzzer
# left under fuzz/artifacts/<target>: a crash, a leak, a timeout or
# out-of-memory input, or clean. The prefixes are libFuzzer's own
# artifact names.
outcome() {
    local target=$1 result=$2 dir="fuzz/artifacts/$1" kind file
    case "$result" in
        success)
            echo "loader-fuzz $target: clean"
            return 0
            ;;
        failure) ;;
        *)
            echo "loader-fuzz $target: did not finish (${result:-not run})"
            return 0
            ;;
    esac
    for kind in crash leak timeout oom slow-unit; do
        for file in "$dir/$kind-"*; do
            [ -e "$file" ] || continue
            case "$kind" in
                crash) echo "loader-fuzz $target: crash, input $(basename "$file") in artifact loader-fuzz-$target" ;;
                leak) echo "loader-fuzz $target: leak, input $(basename "$file") in artifact loader-fuzz-$target" ;;
                *) echo "loader-fuzz $target: timeout/out-of-memory, input $(basename "$file") in artifact loader-fuzz-$target" ;;
            esac
            return 0
        done
    done
    echo "loader-fuzz $target: failed with no libFuzzer artifact (a build or toolchain failure; see the log)"
}

case "${1:-}" in
    install) install ;;
    seed) seed "${2:?target}" ;;
    restore) restore "${2:?target}" ;;
    build) shift; build "$@" ;;
    run) run "${2:?target}" ;;
    minimize) minimize "${2:?target}" ;;
    outcome) outcome "${2:?target}" "${3:-}" ;;
    *)
        echo "usage: $0 {install|seed <target>|restore <target>|build [args]|run <target>|minimize <target>|outcome <target> <step result>}" >&2
        exit 2
        ;;
esac
