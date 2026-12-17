#!/bin/bash
# Build the ppu_issue_address_forms probe: whether an addi's result
# reaches the address of a cache operation, a floating-point access or a
# vector access later than it reaches a dependent addi, timed with mftb.
NAME=ppu_issue_address_forms
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
