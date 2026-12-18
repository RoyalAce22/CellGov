# Command text shared by ci.sh, fuzz.sh and sweeps.sh. Each script
# sources this file by its own directory, so a workflow can run any one
# of them alone.

# smoke_set_args <artifacts dir>: sets `smoke_args` to the CLI arguments
# of the fuzz smoke set, which writes its findings under the directory.
smoke_set_args() {
    smoke_args=(dev fuzz smoke --artifacts-dir "$1"
        --regressions crates/cellgov_fuzz/regressions
        --spu-references crates/cellgov_fuzz/tests/fixtures/spu_reference)
}

# tests_passed <log> <count>: succeeds when the `cargo test` log holds the
# result line of a run in which exactly <count> tests passed. A filter
# that matches no test passes with "0 passed", so a job that names its
# tests checks that they ran.
tests_passed() {
    case "$(< "$1")" in
        *"test result: ok. $2 passed"*) ;;
        *) return 1 ;;
    esac
}
