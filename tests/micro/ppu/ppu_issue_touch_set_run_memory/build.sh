#!/bin/bash
# Build the ppu_issue_touch_set_run_memory probe: whether a run of more
# than 8 touches of memory lines in one L1 set holds the thread about
# one memory trip per touch past the eighth, with rings whose touches
# never find their lines in the L2, timed with mftb.
NAME=ppu_issue_touch_set_run_memory
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
