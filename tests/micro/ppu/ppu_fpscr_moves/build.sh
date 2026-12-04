#!/bin/bash
# Build the ppu_fpscr_moves probe: the FPSCR move instructions and the
# CR1 copy of a floating-point record form.
NAME=ppu_fpscr_moves
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
