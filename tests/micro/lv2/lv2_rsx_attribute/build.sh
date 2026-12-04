#!/bin/bash
# Build the lv2_rsx_attribute probe: what sys_rsx_attribute answers a
# game once libgcm has brought up an RSX context.
NAME=lv2_rsx_attribute
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
