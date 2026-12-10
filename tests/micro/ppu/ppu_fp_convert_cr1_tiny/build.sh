#!/bin/bash
# Build the ppu_fp_convert_cr1_tiny probe: the CR1 copy of the
# floating-point conversion record forms (fctiw., fctiwz., fctid.,
# fctidz., frsp., fcfid.) and frsp results in the single denormal
# range. ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_convert_cr1_tiny
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
