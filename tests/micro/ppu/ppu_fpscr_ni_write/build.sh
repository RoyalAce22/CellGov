#!/bin/bash
# Build the ppu_fpscr_ni_write probe: whether the FPSCR moves can set NI
# (bit 29) and the reserved bit 20.
NAME=ppu_fpscr_ni_write
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
