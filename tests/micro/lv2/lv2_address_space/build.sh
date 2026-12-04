#!/bin/bash
# Build the lv2_address_space probe: where the user address space puts
# the stacks, the pages below the image, and what an RSX context maps.
NAME=lv2_address_space
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
