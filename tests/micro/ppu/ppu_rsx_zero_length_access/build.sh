#!/bin/bash
# Build the ppu_rsx_zero_length_access probe: an lvrx and an stvrx at a
# quadword-aligned EA and an stswx with a zero count inside RSX
# local memory once libgcm has brought up an RSX context.
NAME=ppu_rsx_zero_length_access
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
