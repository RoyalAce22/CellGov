#!/bin/bash
# Build the ppu_issue_vscr_queue probe: whether fixed-point instructions
# issue past a vector instruction held at an mtvscr fence, timed with mftb.
NAME=ppu_issue_vscr_queue
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
