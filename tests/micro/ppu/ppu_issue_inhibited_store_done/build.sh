#!/bin/bash
# Build the ppu_issue_inhibited_store_done probe: what a caching-inhibited
# store after a caching-inhibited load costs, by which of the two misses
# the data ERAT, and how long a sync or eieio after such a store waits,
# timed with mftb.
NAME=ppu_issue_inhibited_store_done
PPU_CFLAGS=-mcpu=cell
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
