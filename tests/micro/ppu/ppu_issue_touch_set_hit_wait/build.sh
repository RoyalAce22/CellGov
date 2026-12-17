#!/bin/bash
# Build the ppu_issue_touch_set_hit_wait probe: how long a load that hits
# the L1 waits after a touch of another line of its L1 set, against the
# distance from the touch, a touch of an L2 line, and a second hit, timed
# with mftb.
NAME=ppu_issue_touch_set_hit_wait
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
