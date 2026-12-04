#!/bin/bash
# Build the ppu_fp_estimate_readout probe: fres and frsqrte over a
# grid, random inputs, every exponent and all four rounding modes.
NAME=ppu_fp_estimate_readout
PPU_CFLAGS=-maltivec
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
