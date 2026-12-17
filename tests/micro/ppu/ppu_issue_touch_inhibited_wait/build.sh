#!/bin/bash
# Build the ppu_issue_touch_inhibited_wait probe: what a caching-inhibited
# load of RSX local memory waits for after eight memory touches, against a
# cacheable load after the same touches, timed with mftb.
NAME=ppu_issue_touch_inhibited_wait
PPU_CFLAGS=-mcpu=cell
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
