#!/bin/bash
# Build the ppu_issue_touch_inhibited_count probe: what a caching-inhibited
# load of RSX local memory waits for after 1, 2, 4 and 8 memory touches,
# and after 8 touches and a run of independent instructions, timed with
# mftb.
NAME=ppu_issue_touch_inhibited_count
PPU_CFLAGS=-mcpu=cell
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
