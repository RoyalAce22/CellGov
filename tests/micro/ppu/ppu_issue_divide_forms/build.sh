#!/bin/bash
# Build the ppu_issue_divide_forms probe: timed PPU signed divide chains
# in their overflow-enable and recording forms, and divw with operands
# whose high words are not sign extensions.
NAME=ppu_issue_divide_forms
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
