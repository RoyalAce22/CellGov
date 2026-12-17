#!/bin/bash
# Build the ppu_issue_derat_inhibited_pairs probe: whether a caching-inhibited
# store and a cancelled touch in RSX local memory load the data ERAT for
# a second access of the same block, timed with mftb.
NAME=ppu_issue_derat_inhibited_pairs
PPU_CFLAGS=-mcpu=cell
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
