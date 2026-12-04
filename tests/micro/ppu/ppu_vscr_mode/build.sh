#!/bin/bash
# Build the ppu_vscr_mode probe: the vector float mode a PPU thread runs
# under.
NAME=ppu_vscr_mode
PPU_CFLAGS=-maltivec
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
