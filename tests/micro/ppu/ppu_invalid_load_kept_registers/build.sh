#!/bin/bash
# Build the ppu_invalid_load_kept_registers probe: the GPRs an invalid lmw, lswi or lswx holds at its interrupt.
NAME=ppu_invalid_load_kept_registers
PPU_LIBS="-lrsx -lgcm_sys"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
