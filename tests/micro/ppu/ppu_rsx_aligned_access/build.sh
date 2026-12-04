#!/bin/bash
# Build the ppu_rsx_aligned_access probe: aligned loads and stores inside RSX
# local memory once libgcm has brought up an RSX context.
NAME=ppu_rsx_aligned_access
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
