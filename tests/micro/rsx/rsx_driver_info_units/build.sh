#!/bin/bash
# Build the rsx_driver_info_units microtest.
NAME=rsx_driver_info_units
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
