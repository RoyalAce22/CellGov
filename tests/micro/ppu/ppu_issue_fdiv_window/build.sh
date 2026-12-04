#!/bin/bash
# Build the ppu_issue_fdiv_window probe: loops of K addi and a bdnz timed
# beside a sibling of back-to-back dependent fdiv, every run kept with
# the sibling's rounds over it.
NAME=ppu_issue_fdiv_window
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
