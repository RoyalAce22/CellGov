#!/bin/bash
# Build the ppu_fpscr_status_writes probe: which FPSCR bits the move
# instructions can change.
NAME=ppu_fpscr_status_writes
. "${COMMON:-/src/../common}/build_microtest.sh"
