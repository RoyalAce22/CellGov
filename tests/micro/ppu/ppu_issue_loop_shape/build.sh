#!/bin/bash
# Build the ppu_issue_loop_shape probe: timed chains beside a sibling
# thread whose loop takes one of four shapes.
NAME=ppu_issue_loop_shape
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
