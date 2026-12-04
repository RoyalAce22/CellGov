#!/bin/bash
# Build the ppu_may_trap_rsx_lswx_n0 probe: an lswx with a zero count
# inside RSX local memory once libgcm has brought up an RSX context.
NAME=ppu_may_trap_rsx_lswx_n0
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
