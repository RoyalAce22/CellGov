#!/bin/bash
# Build the ppu_issue_touch_miss_wait probe: whether a load that misses
# the L1 waits for the turns of a burst of memory touches, at several
# distances, timed with mftb.
NAME=ppu_issue_touch_miss_wait
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
