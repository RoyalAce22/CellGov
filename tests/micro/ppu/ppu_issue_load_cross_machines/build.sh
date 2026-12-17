#!/bin/bash
# Build the ppu_issue_load_cross_machines probe: runs of loads that each
# cross into a second line the L2 does not hold, beside runs of loads of
# one line.
NAME=ppu_issue_load_cross_machines
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
