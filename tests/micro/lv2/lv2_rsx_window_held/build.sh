#!/bin/bash
# Build the lv2_rsx_window_held hardware probe: where libgcm's RSX
# context window opens when 330 already holds the granule it uses.
NAME=lv2_rsx_window_held
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
