#!/bin/bash
# Build the ppu_touch_inhibited probe: whether a touch of a line in RSX
# local memory, once libgcm has brought up an RSX context, places a line
# in the L1 data cache.
NAME=ppu_touch_inhibited
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
