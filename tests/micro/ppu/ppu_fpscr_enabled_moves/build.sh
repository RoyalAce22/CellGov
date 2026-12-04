#!/bin/bash
# Build the ppu_fpscr_enabled_moves probe: whether an FPSCR move that
# sets an exception bit and its enable bit together raises an interrupt.
NAME=ppu_fpscr_enabled_moves
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
