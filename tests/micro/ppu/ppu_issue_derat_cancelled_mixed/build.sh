#!/bin/bash
# Build the ppu_issue_derat_cancelled_mixed probe: whether a store to a
# block of RSX local memory lets a later cancelled touch of the block
# skip the data ERAT wait, timed with mftb.
NAME=ppu_issue_derat_cancelled_mixed
PPU_CFLAGS=-mcpu=cell
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
