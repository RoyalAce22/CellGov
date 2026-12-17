#!/bin/bash
# Build the ppu_issue_touch_run_distance probe: how long a load of an L1
# line waits after a long run of touches of memory lines, with a chain or
# no-ops of several lengths between, timed with mftb.
NAME=ppu_issue_touch_run_distance
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
