#!/bin/bash
# Build the ppu_issue_dcbf_miss_barrier_gap probe: loops of a dcbf of a line
# the L2 does not hold, some dependent addi, an lwsync or an isync and a
# chain of dependent addi.
NAME=ppu_issue_dcbf_miss_barrier_gap
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
