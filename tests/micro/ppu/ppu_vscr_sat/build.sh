#!/bin/bash
# Build the ppu_vscr_sat probe: the VSCR register widths, reserved bits
# and SAT.
NAME=ppu_vscr_sat
PPU_CFLAGS=-maltivec
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
