#!/bin/bash
# Build the rsx_fifo_read_ahead probe: how far GET goes ahead of the
# commands that the RSX runs.
NAME=rsx_fifo_read_ahead
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
