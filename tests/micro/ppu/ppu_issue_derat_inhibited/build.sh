#!/bin/bash
# Build the ppu_issue_derat_inhibited probe: what a caching-inhibited
# load, a caching-inhibited store and a cancelled touch in RSX local
# memory cost in blocks that the data ERAT does not hold, timed with mftb.
NAME=ppu_issue_derat_inhibited
PPU_CFLAGS=-mcpu=cell
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
