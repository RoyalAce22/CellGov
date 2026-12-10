#!/bin/bash
# Build the rsx_window_block_end microtest.
NAME=rsx_window_block_end
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
