#!/bin/bash
# Build the ppu_fault_unit_bits probe: the saved MSR at the interrupt of a floating-point or vector load or store.
NAME=ppu_fault_unit_bits
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
