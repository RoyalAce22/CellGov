#!/bin/bash
# Build the ppu_issue_touch_kill_entry probe: whether a dcbf or a load of
# a line that a touch still brings frees that touch's entry of a full
# touch queue for a ninth touch, timed with mftb.
NAME=ppu_issue_touch_kill_entry
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
