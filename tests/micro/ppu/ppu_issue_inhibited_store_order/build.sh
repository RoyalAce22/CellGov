#!/bin/bash
# Build the ppu_issue_inhibited_store_order probe: what a caching-inhibited
# store after a caching-inhibited load costs with a sync or an eieio
# between them, by which of the two misses the data ERAT,
# timed with mftb.
NAME=ppu_issue_inhibited_store_order
PPU_CFLAGS=-mcpu=cell
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
