#!/bin/bash
# Build the ppu_issue_address_flush probe: whether an addi's result
# reaches the address of a dcbf, a dcbst or a dcbz later than it reaches
# a dependent addi, timed with mftb.
NAME=ppu_issue_address_flush
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
