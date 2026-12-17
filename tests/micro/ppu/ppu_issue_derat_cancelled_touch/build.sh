#!/bin/bash
# Build the ppu_issue_derat_cancelled_touch probe: which of two or three
# cancelled touches of one block of RSX local memory wait for the data
# ERAT, alone and after a store to the block, timed with mftb.
NAME=ppu_issue_derat_cancelled_touch
PPU_CFLAGS=-mcpu=cell
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
