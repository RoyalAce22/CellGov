#!/bin/bash
# Build the ppu_issue_range_registers probe: timed PPU pairs whose second
# instruction reads a register the first touches past the ones it names
# first (a wrapped lswi target, a late stmw source, the XER of mullwo).
NAME=ppu_issue_range_registers
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
