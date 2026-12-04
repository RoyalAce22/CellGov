#!/bin/bash
# Build the ppu_fp_status_writeback probe: the FPSCR status one
# arithmetic or estimate instruction writes.
NAME=ppu_fp_status_writeback
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
