#!/bin/bash
# Build the ppu_issue_touch_run_loads probe: when the lines of a long run
# of touches of memory lines arrive, and what a load between the touches
# does to the run, timed with mftb.
NAME=ppu_issue_touch_run_loads
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
