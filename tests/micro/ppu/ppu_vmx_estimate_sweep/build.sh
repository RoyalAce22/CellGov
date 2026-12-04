#!/bin/bash
# Build the ppu_vmx_estimate_sweep probe: a model of vrefp, vrsqrtefp,
# vexptefp and vlogefp against the instructions over all 2^32 inputs.
NAME=ppu_vmx_estimate_sweep
PPU_CFLAGS=-maltivec
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
