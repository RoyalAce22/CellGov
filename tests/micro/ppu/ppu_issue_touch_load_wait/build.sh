#!/bin/bash
# Build the ppu_issue_touch_load_wait probe: what a load right after a
# memory touch waits for, with 0 to 8 independent instructions between,
# a load of an L2 line, no load at all, and eight touches with and
# without an addi between them, timed with mftb.
NAME=ppu_issue_touch_load_wait
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
