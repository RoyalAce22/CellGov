#!/bin/bash
# Build the ppu_issue_touch_reload probe: what a second dcbt of a line,
# sent after touches of other lines in its L1 set push the first touch's
# copy out of the L1, does to a later load, timed with mftb.
NAME=ppu_issue_touch_reload
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
