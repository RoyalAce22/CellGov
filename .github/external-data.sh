#!/usr/bin/env bash
# Self-hosted external-data gate. Command logs stay on the runner; Actions sees
# only statuses and the aggregate anchor tally.
#
# The workflow `.github/private/external-data.yml` runs this script. It sits
# outside `.github/workflows/` and runs only in the private repository, on the
# self-hosted Windows runner: on each push to `main`, weekly, and on dispatch.
#
# The runner sets three environment variables:
# - CELLGOV_CI_LOG_DIR: the directory that keeps each run's command logs.
# - CELLGOV_PS3_VFS_ROOT: the operator store's `dev_hdd0` directory.
# - CELLGOV_DUMPS_DIR: the dump root that holds the LV2 kernel fixtures.
# The feature list comes from EXTERNAL_DATA_FEATURES in `.github/ci.env`.
#
# The test step is its own `cargo test --workspace` with every external-data
# feature but the live-console one. It runs every test of every crate, so it
# also runs the feature-gated unit tests that the nextest filter of
# `ci.sh data` leaves out. `ci.sh data` runs the data suites only and records
# each run in the operator's ledger.

set -euo pipefail

# Each gate command below runs as `command || status=$?`, which `set -e`
# does not stop on, so a failed test run still reaches the anchor sweep
# and the script reports each command's result.
listed_features="$(. .github/ci.env && printf '%s' "${EXTERNAL_DATA_FEATURES//[[:space:]]/}")" ||
    listed_features=
test -n "$listed_features" || { echo "external-data tests: configuration failed"; exit 2; }
# The live-console suite drives the PS3, so it runs only on the operator's
# request, as in `ci.sh data`. A renamed feature fails the run, so the suite
# never comes back on unnoticed.
live_console_feature=runner_ps3/ps3-hardware
external_data_features=
live_console_listed=0
IFS=, read -ra feature_list <<<"$listed_features"
for feature in "${feature_list[@]}"; do
    if [ "$feature" = "$live_console_feature" ]; then
        live_console_listed=1
    else
        external_data_features+=${external_data_features:+,}$feature
    fi
done
test "$live_console_listed" = 1 || {
    echo "external-data tests: $live_console_feature is not in EXTERNAL_DATA_FEATURES"; exit 2;
}
test -n "${CELLGOV_CI_LOG_DIR:-}" || { echo "external-data tests: runner log directory is not configured"; exit 2; }
test -n "${CELLGOV_PS3_VFS_ROOT:-}" || { echo "anchor regression check: VFS root is not configured"; exit 2; }
test -n "${CELLGOV_DUMPS_DIR:-}" || { echo "external-data tests: dump root is not configured"; exit 2; }

dumps_root="$(cygpath -u "$CELLGOV_DUMPS_DIR")"
missing_kernels=0
while IFS=$'\t' read -r pup_sha256 _; do
    [ "$pup_sha256" = "pup_sha256" ] && continue
    if [ ! -f "$dumps_root/lv2-census/$pup_sha256/lv2_kernel.elf" ]; then
        missing_kernels=$((missing_kernels + 1))
    fi
done < docs/reference/lv2/tables/kernel.tsv
if [ "$missing_kernels" -ne 0 ]; then
    echo "external-data setup: $missing_kernels required LV2 kernel fixtures are missing"
    exit 2
fi

run_dir="$CELLGOV_CI_LOG_DIR/${GITHUB_RUN_ID:-local}-${GITHUB_RUN_ATTEMPT:-1}"
mkdir -p "$run_dir"

# External-data tests use the checkout-relative default store so they remain
# fresh-clone safe when their features are off. Mount the operator store only
# for this feature-gated run, then remove the junction before the job exits.
workspace_root="$(cygpath -u "${GITHUB_WORKSPACE:-$PWD}")"
ps3_vfs_root="$(cygpath -u "$CELLGOV_PS3_VFS_ROOT")"
operator_vfs_root="$(dirname "$ps3_vfs_root")"
workspace_vfs="$workspace_root/vfs"
export CELLGOV_CI_WORKSPACE_VFS="$(cygpath -w "$workspace_vfs")"
export CELLGOV_CI_OPERATOR_VFS="$(cygpath -w "$operator_vfs_root")"

test "$(basename "$ps3_vfs_root")" = "dev_hdd0" || {
    echo "external-data tests: PS3 VFS root must name dev_hdd0"; exit 2;
}
test -d "$operator_vfs_root/.cellgov/installs" || {
    echo "external-data tests: operator store has no install records"; exit 2;
}
# Removes the checkout's junction without touching the files behind it. A
# killed run runs no EXIT trap, so the next run calls this before it mounts.
# Anything at the path that is not a junction is left alone and fails the run.
unmount_operator_vfs() {
    local status=0
    powershell.exe -NoLogo -NoProfile -NonInteractive -Command '
        $ErrorActionPreference = "Stop"
        $path = $env:CELLGOV_CI_WORKSPACE_VFS
        $item = Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
        if ($null -eq $item) { exit 0 }
        if ($item.LinkType -ne "Junction") { exit 3 }
        [System.IO.Directory]::Delete($path, $false)
        if (Test-Path -LiteralPath $path) { exit 4 }' >/dev/null 2>&1 || status=$?
    case $status in
        0) return 0 ;;
        3) echo "external-data tests: checkout VFS path exists and is not a junction" ;;
        *) echo "external-data tests: operator VFS junction removal failed" ;;
    esac
    return 1
}

unmount_operator_vfs || exit 2

powershell.exe -NoLogo -NoProfile -NonInteractive -Command \
    '$ErrorActionPreference = "Stop"; New-Item -ItemType Junction -Path $env:CELLGOV_CI_WORKSPACE_VFS -Target $env:CELLGOV_CI_OPERATOR_VFS | Out-Null' || {
        echo "external-data tests: operator VFS mount failed"; exit 2;
    }

trap 'unmount_operator_vfs || exit 2' EXIT

tests_status=0
cargo test --workspace --locked --features "$external_data_features" \
    >"$run_dir/external-data-tests.log" 2>&1 || tests_status=$?
if [ "$tests_status" -eq 0 ]; then
    echo "external-data tests: pass"
else
    echo "external-data tests: fail (exit $tests_status)"
fi

build_status=0
cargo build --release --locked -p cellgov_cli --features decrypt \
    >"$run_dir/anchor-build.log" 2>&1 || build_status=$?

# Prints the sweep's tally line from the file `--save-tally` wrote: a
# `cells`, `verdict` header, then one count per verdict. A missing,
# malformed or empty file fails with a message.
anchor_tally() {
    local file=$1 header cells verdict declared=0 parts=
    [ -f "$file" ] || { echo "boot bench --all: the sweep wrote no tally"; return 1; }
    {
        IFS= read -r header || header=
        [ "$header" = $'cells\tverdict' ] || {
            echo "boot bench --all: the tally file has no header"; return 1;
        }
        while IFS=$'\t' read -r cells verdict; do
            [[ $cells =~ ^[1-9][0-9]*$ ]] && [ -n "$verdict" ] || {
                echo "boot bench --all: malformed tally row: $cells $verdict"; return 1;
            }
            declared=$((declared + cells))
            parts+="${parts:+, }$cells $verdict"
        done
    } <"$file"
    [ "$declared" -gt 0 ] || { echo "boot bench --all: the tally counts no cell"; return 1; }
    echo "boot bench --all: $declared declared cell(s): $parts"
}

anchor_status=0
if [ "$build_status" -eq 0 ]; then
    tally_file="$run_dir/anchor-tally.tsv"
    rm -f "$tally_file"
    target/release/cellgov.exe --vfs-root "$CELLGOV_PS3_VFS_ROOT" \
        --no-color --no-progress --no-input boot bench --all --runs 1 \
        --save-tally "$tally_file" \
        >"$run_dir/anchor-sweep.log" 2>&1 || anchor_status=$?
    if ! anchor_tally "$tally_file"; then
        echo "boot bench --all: no tally (exit $anchor_status)"
        [ "$anchor_status" -ne 0 ] || anchor_status=1
    fi
else
    anchor_status=$build_status
    echo "boot bench --all: build failed (exit $build_status)"
fi

if [ "$tests_status" -ne 0 ] || [ "$anchor_status" -ne 0 ]; then
    exit 1
fi
