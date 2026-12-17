#!/bin/bash
# Build the ppu_issue_set_retention probe: which lines of one L1 set the
# L1 keeps from one pass to the next, for loads and touches that cycle
# 1 to 8 lines through the set, timed with mftb.
NAME=ppu_issue_set_retention
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
