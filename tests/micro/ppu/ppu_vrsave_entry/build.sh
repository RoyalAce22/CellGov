#!/bin/bash
# Build the ppu_vrsave_entry probe: the VRSAVE value a PPU thread sees
# at entry.
NAME=ppu_vrsave_entry
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
