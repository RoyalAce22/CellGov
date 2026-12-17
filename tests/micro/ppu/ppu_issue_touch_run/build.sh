#!/bin/bash
# Build the ppu_issue_touch_run probe: whether a long run of touches of
# memory lines holds the thread once a queue of pending touches is full,
# and whether a touch past that point is kept, timed with mftb.
NAME=ppu_issue_touch_run
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
