#!/bin/bash
# Build the ppu_issue_victim_layout probe: whether what a touch and a hit
# on its reload's victim cost changes with the buffer and the L2 sets of
# the set's lines, or from one round of the loops to the next, timed
# with mftb.
NAME=ppu_issue_victim_layout
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
