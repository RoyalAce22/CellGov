#!/bin/bash
# Build the ppu_issue_derat_cacheops probe: what dcbz, dcbf, dcbst and
# icbi cost in blocks that the data ERAT does not hold, and what a touch
# of the same block right after each costs, timed with mftb.
NAME=ppu_issue_derat_cacheops
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
