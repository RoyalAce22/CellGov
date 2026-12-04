#!/bin/bash
# Build the ppu_vmx_estimate_readout probe: vrefp, vrsqrtefp, vexptefp
# and vlogefp over a grid, random inputs and every exponent.
NAME=ppu_vmx_estimate_readout
PPU_CFLAGS=-maltivec
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
