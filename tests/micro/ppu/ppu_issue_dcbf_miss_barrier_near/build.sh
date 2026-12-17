#!/bin/bash
# Build the ppu_issue_dcbf_miss_barrier_near probe: loops of a dcbf of a line
# the L2 does not hold, some dependent addi, an lwsync and a
# chain of dependent addi.
NAME=ppu_issue_dcbf_miss_barrier_near
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
