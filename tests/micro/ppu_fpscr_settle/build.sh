#!/bin/bash
# Build the ppu_fpscr_settle probe: whether an FPSCR write reads back at
# once or after a delay, and the mffs high word.
NAME=ppu_fpscr_settle
. "${COMMON:-/src/../common}/build_microtest.sh"
