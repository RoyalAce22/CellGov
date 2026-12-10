#!/bin/bash
# Build the ppu_fp_load_offsets_modes probe: the floating-point double
# loads at word-aligned, doubleword-misaligned addresses, and every
# floating-point load form under an FPSCR that is not clear on entry.
#
# The probe has no C of its own: it is table driven, so
# build_microtest.sh builds common/cases/main.c with ppu/ on the include
# path. ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
#
# Every 64-bit constant a case needs -- the seed of the target FPR, the
# entry CR, XER and FPSCR, the index in r5 and the bytes of the memory
# buffer -- is initialized data in the rendered cgov_case_data, which
# the driver reads with ld and lfd. Nothing here builds a doubleword
# with lis / sldi 16 / ori, so the build step that rewrites
# "sldi rN,rN,16" into "slwi" cannot change what a case loads.
NAME=ppu_fp_load_offsets_modes
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
