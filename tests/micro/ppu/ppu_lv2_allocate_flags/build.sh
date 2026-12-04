#!/bin/bash
# Build the ppu_lv2_allocate_flags probe: the memory allocate call with
# and without a page-size flag and with a size wider than 32 bits, each
# call timed alone with mftb.
NAME=ppu_lv2_allocate_flags
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
