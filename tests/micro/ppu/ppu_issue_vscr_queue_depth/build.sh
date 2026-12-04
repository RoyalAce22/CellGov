#!/bin/bash
# Build the ppu_issue_vscr_queue_depth probe: how many vector instructions
# an mtvscr fence holds before IS2 stalls, timed with mftb.
NAME=ppu_issue_vscr_queue_depth
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
