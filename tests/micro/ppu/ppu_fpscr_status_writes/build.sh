#!/bin/bash
# Build the ppu_fpscr_status_writes probe: which FPSCR bits the move
# instructions can change.
NAME=ppu_fpscr_status_writes
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
