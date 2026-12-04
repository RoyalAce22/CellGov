#!/bin/bash
# Build the ppu_issue_fdiv_chain probe: dependent and independent loops
# timed beside two shapes of a sibling of back-to-back dependent fdiv,
# every run kept with the sibling's rounds over it.
NAME=ppu_issue_fdiv_chain
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
