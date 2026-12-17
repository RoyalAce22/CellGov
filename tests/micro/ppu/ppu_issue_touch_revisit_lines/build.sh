#!/bin/bash
# Build the ppu_issue_touch_revisit_lines probe: how many revisited lines
# of an L1 set miss on each visit after a touch of a memory line, and
# which of them the set holds when the pass ends, timed with mftb.
NAME=ppu_issue_touch_revisit_lines
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
