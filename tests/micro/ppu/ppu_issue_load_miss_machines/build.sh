#!/bin/bash
# Build the ppu_issue_load_miss_machines probe: a store to a line the L2
# does not hold after a run of touches or loads of lines it does not hold,
# and a load miss after a run of such stores.
NAME=ppu_issue_load_miss_machines
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
