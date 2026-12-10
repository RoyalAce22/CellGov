#!/bin/bash
# Build the rsx_label_caching_inhibited microtest.
NAME=rsx_label_caching_inhibited
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
