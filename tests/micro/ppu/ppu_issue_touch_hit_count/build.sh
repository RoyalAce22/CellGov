#!/bin/bash
# Build the ppu_issue_touch_hit_count probe: whether a touch that finds
# its line in the L1 counts toward the touches of a set that a load of a
# touched line waits behind, timed with mftb.
NAME=ppu_issue_touch_hit_count
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
