#!/bin/bash
# Build the ppu_ctrl_threads probe: the CTRL value each of three PPU
# threads reads while all three run at once.
NAME=ppu_ctrl_threads
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
