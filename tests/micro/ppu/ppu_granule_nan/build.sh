#!/bin/bash
# Build the ppu_granule_nan probe: the NaNs the PPU FPU generates and
# propagates, the bytes one dcbz zeroes, and the reservation granule.
NAME=ppu_granule_nan
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
