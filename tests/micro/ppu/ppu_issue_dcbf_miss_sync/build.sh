#!/bin/bash
# Build the ppu_issue_dcbf_miss_sync probe: loops of a dcbf of a line the
# L2 does not hold, one barrier and a chain of dependent addi.
NAME=ppu_issue_dcbf_miss_sync
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
