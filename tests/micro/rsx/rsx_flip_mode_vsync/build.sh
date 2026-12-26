#!/bin/bash
# Build the rsx_flip_mode_vsync hardware probe.
NAME=rsx_flip_mode_vsync
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
