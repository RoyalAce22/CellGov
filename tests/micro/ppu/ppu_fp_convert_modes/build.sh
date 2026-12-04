#!/bin/bash
# Build the ppu_fp_convert_modes probe: fctiw, fctiwz, fctid, fctidz,
# fcfid and frsp in each FPSCR rounding mode.
NAME=ppu_fp_convert_modes
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
