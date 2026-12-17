#!/bin/bash
# Build the ppu_issue_inhibited_store_gap probe: what a caching-inhibited
# store after a caching-inhibited load costs with 0 to 512 independent
# addi between them, by which of the two misses the data ERAT, timed with
# mftb.
NAME=ppu_issue_inhibited_store_gap
PPU_CFLAGS=-mcpu=cell
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
