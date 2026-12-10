#!/bin/bash
# Build the rsx_driver_queue_reservation microtest.
NAME=rsx_driver_queue_reservation
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
