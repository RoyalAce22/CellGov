#!/bin/bash
# Build the ppu_issue_multiple_pair_addi probe: how independent addi
# around a store multiple and a load multiple of the same bytes change
# the pair's cost, timed with mftb.
NAME=ppu_issue_multiple_pair_addi
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
