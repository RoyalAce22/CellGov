#!/bin/bash
# Build the ppu_may_trap_rsx_stwcx probe: an stwcx. inside RSX
# local memory once libgcm has brought up an RSX context.
NAME=ppu_may_trap_rsx_stwcx
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
