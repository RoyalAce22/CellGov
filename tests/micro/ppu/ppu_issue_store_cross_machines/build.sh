#!/bin/bash
# Build the ppu_issue_store_cross_machines probe: runs of stores that each
# cross into a second line the L2 does not hold, beside runs of stores to
# one line.
NAME=ppu_issue_store_cross_machines
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
