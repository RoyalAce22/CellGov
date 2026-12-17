#!/bin/bash
# Build the ppu_issue_store_miss_machines probe: how long a sync waits
# after a run of stores to lines the L2 does not hold, and after two
# stores to lines of one L2 congruence class.
NAME=ppu_issue_store_miss_machines
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
