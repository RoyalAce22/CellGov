#!/bin/bash
# Build the lv2_mmapper_rsx_window hardware probe: where 330 places a
# game process's areas before and after libgcm opens an RSX context.
NAME=lv2_mmapper_rsx_window
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
