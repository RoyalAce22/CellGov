#!/usr/bin/env bash
# The scheduled fuzz jobs: the long runs a continuous build never pays for.
# Every command here reads the same library, result and artifact contracts
# as the bounded smoke set in ci.sh; only the budgets differ.

set -euo pipefail

cases="${FUZZ_CASES:-20000}"
trials="${FUZZ_TRIALS:-10}"
raw_words="${FUZZ_RAW_WORDS:-16777216}"
out="${FUZZ_OUT:-target/fuzz-scheduled}"
regressions=crates/cellgov_fuzz/regressions
spu_references=crates/cellgov_fuzz/tests/fixtures/spu_reference

cellgov() {
    cargo run --release -p cellgov_cli --locked -- "$@"
}

# Each job's output starts empty. The workflow restores `target` from its
# cache, and a stored artifact refuses a later finding at the same path
# whose evidence differs; a stale result would also upload as this run's.
fresh() {
    rm -rf "$1"
    mkdir -p "$1"
}

campaigns() {
    fresh "$out/campaigns"
    for engine in ppu-instruction ppu-sequence spu-instruction spu-sequence; do
        for strategy in structured raw-words; do
            cellgov dev fuzz "$engine" --strategy "$strategy" --seed 1 --count "$cases" \
                --reduction on-finding --artifacts-dir "$out/campaigns/$engine-$strategy"
        done
    done
}

# A raw scan keeps its panic samples as scanned; the command refuses a
# reduction request as usage.
raw() {
    fresh "$out/raw"
    for decoder in ppu spu; do
        cellgov dev fuzz raw "$decoder" --start 0 --count "$raw_words" \
            --output "$out/raw/$decoder.json"
    done
}

evaluate() {
    fresh "$out/evaluation"
    for engine in ppu-instruction ppu-sequence spu-instruction spu-sequence; do
        cellgov dev fuzz evaluate "$engine" --trials "$trials" --cases $((cases / 10)) \
            --output "$out/evaluation/$engine.json"
    done
}

# The engine's reach claims whose campaigns scale with the descriptor
# registry: too long for the continuous build, so they are ignored there
# and run here. The SPU DMA-put claim runs 768 cases per SPU descriptor;
# at 194 descriptors (149,000 cases) its release run took 20 s on Linux
# and 25 s on Windows on one workstation (2026-10-21).
#
# A filter that matches no test passes with "0 passed", so the job
# requires each test named here to have passed, and no other test to have
# run. A rename or a new ignored reach test turns it red until this list
# follows. The log is kept in the job's output, as the sweeps' logs are.
reach_tests=(
    structured_spu_state_bias_reaches_a_dma_put_and_a_conditional_store
)

reach() {
    fresh "$out/reach"
    cargo test --release -p cellgov_fuzz --locked --test it -- --ignored engine_tests:: 2>&1 \
        | tee "$out/reach/reach.log"
    local log name missing=0
    log=$(< "$out/reach/reach.log")
    for name in "${reach_tests[@]}"; do
        case "$log" in
            *"test engine_tests::$name ... ok"*) ;;
            *) echo "fuzz reach: engine_tests::$name did not pass" >&2; missing=1 ;;
        esac
    done
    case "$log" in
        *"test result: ok. ${#reach_tests[@]} passed"*) ;;
        *) echo "fuzz reach: expected ${#reach_tests[@]} test(s) to run and pass" >&2; missing=1 ;;
    esac
    return "$missing"
}

smoke() {
    fresh "$out/smoke"
    cellgov dev fuzz smoke --artifacts-dir "$out/smoke" --regressions "$regressions" \
        --spu-references "$spu_references"
}

# The long SPU sweep: every SPU engine and strategy at a budget that scales
# with the descriptor registry, held to the smoke floors and the promoted
# regressions. A filter that matches no test passes with "0 passed", so the
# job requires the one sweep test to have run. The log is a file in the
# job's output, not /dev/stderr, which Git Bash on the Windows runner does
# not have; the artifact then keeps the sweep's output.
#
# The sweep runs 1024 cases per SPU descriptor on each instruction engine
# and 256 on each sequence engine. At 194 descriptors (496,640 cases) its
# release run took 107 s on Linux and 124 s on Windows on one workstation
# (2026-10-21), against the step's 170 minutes.
spu() {
    fresh "$out/spu"
    cargo test --release -p cellgov_fuzz --locked --test it -- --ignored spu_sweep:: 2>&1 \
        | tee "$out/spu/sweep.log"
    case "$(< "$out/spu/sweep.log")" in
        *"test result: ok. 1 passed"*) ;;
        *) echo "fuzz spu: the sweep test did not run" >&2; return 1 ;;
    esac
}

# The long PPU sweep, as the SPU one: 1024 cases per PPU descriptor on
# each instruction engine and 256 on each sequence engine. At 396
# descriptors (1,013,760 cases) its release run took 47 s on Windows on
# one workstation (2026-10-29).
ppu() {
    fresh "$out/ppu"
    cargo test --release -p cellgov_fuzz --locked --test it -- --ignored ppu_sweep:: 2>&1 \
        | tee "$out/ppu/sweep.log"
    case "$(< "$out/ppu/sweep.log")" in
        *"test result: ok. 1 passed"*) ;;
        *) echo "fuzz ppu: the sweep test did not run" >&2; return 1 ;;
    esac
}

# Names a job's outcome from its exit status: clean, a timeout, killed
# (out of memory), or a finding with the files the uploaded artifact
# holds for it. A job that failed before it wrote its output has no
# output directory, and that counts as zero files, not as a second failure.
outcome() {
    local job=$1 status=$2 artifact=$3 files
    case "$status" in
        "") echo "fuzz $job: did not finish (no exit status recorded)" ;;
        0) echo "fuzz $job: clean" ;;
        124) echo "fuzz $job: timeout (the step's time budget ran out)" ;;
        127) echo "fuzz $job: did not start (exit 127, a command was not found)" ;;
        137) echo "fuzz $job: killed, most likely out of memory (exit 137)" ;;
        *)
            files=0
            if [ -d "$out/$job" ]; then
                files=$(find "$out/$job" -type f | wc -l | tr -d '[:space:]')
            fi
            echo "fuzz $job: finding or refusal (exit $status); $files file(s) in artifact $artifact"
            ;;
    esac
}

case "${1:-}" in
    outcome) outcome "${2:?job}" "${3:-}" "${4:?artifact name}" ;;
    campaigns) campaigns ;;
    raw) raw ;;
    evaluate) evaluate ;;
    reach) reach ;;
    spu) spu ;;
    ppu) ppu ;;
    smoke) smoke ;;
    *)
        echo "usage: $0 {campaigns|raw|evaluate|reach|spu|ppu|smoke|outcome <job> <status> <artifact>}" >&2
        exit 2
        ;;
esac
