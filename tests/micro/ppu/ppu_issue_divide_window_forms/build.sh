#!/bin/bash
# Build the ppu_issue_divide_window_forms probe: loops of K addi and a
# bdnz timed beside a sibling of back-to-back dependent fsqrt, fdivs,
# fsqrts or divd, every run kept with the sibling's rounds over it.
NAME=ppu_issue_divide_window_forms
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
