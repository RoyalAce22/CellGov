#!/bin/bash
# Build the ppu_issue_vscr_fdiv probe: what an FP divide or square root
# costs when an mtvscr fence holds it, timed with mftb.
NAME=ppu_issue_vscr_fdiv
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
