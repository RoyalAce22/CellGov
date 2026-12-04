#!/bin/bash
# Build the ppu_issue_stall_pending probe: a touch, a flush, a store back
# and an mtvscr fence, each with a load or a vector instruction after it,
# beside a stalling sibling thread.
NAME=ppu_issue_stall_pending
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
