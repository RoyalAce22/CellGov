#!/bin/bash
# Build the ppu_issue_flush_miss_machines probe: a run of stores to lines
# the L2 does not hold, right after a run of dcbf of lines it does not
# hold, with and without a sync between the two.
NAME=ppu_issue_flush_miss_machines
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
