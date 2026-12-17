#!/bin/bash
# Build the ppu_issue_touch_again probe: what a second touch of a line
# that a first touch still brings does to a later load of the line,
# after touches in its L1 set that miss or hit, timed with mftb.
NAME=ppu_issue_touch_again
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
