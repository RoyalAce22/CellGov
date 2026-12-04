#!/bin/bash
# Build the ppu_issue_stall_kinds probe: loops of addi, a hit, a store,
# a store and its reload, and an mtvscr with a vaddubm, each with 0, 2, 4
# or 8 addi, alone and beside a stalling sibling thread.
NAME=ppu_issue_stall_kinds
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
