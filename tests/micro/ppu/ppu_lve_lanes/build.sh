#!/bin/bash
# Build the ppu_lve_lanes probe: what the vector element loads leave in
# the lanes of vD they do not name.
NAME=ppu_lve_lanes
PPU_CFLAGS=-maltivec
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
