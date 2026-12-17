#!/bin/bash
# Build the ppu_issue_derat_memory probe: what a store, a load of a line
# that misses the L2 and a load across a 4 KB block boundary cost in
# blocks that the data ERAT does not hold, timed with mftb.
NAME=ppu_issue_derat_memory
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
