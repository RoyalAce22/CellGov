#!/bin/bash
# Build the ppu_may_trap_rsx_lswi probe: a word-aligned four-byte lswi inside RSX
# local memory once libgcm has brought up an RSX context.
NAME=ppu_may_trap_rsx_lswi
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
