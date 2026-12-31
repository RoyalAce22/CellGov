#!/bin/bash
# Build the rsx_fifo_times probe: when GET, the reference word and a label
# change after a store of PUT.
NAME=rsx_fifo_times
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
