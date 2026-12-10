#!/bin/bash
# Build the rsx_driver_queue_chain probe: a run of RSX driver-queue
# methods into one cleared flag word, and two methods back to back.
NAME=rsx_driver_queue_chain
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
