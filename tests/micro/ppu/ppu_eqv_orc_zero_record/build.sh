#!/bin/bash
# Build the ppu_eqv_orc_zero_record probe: the zero-result record forms
# of eqv. and orc.. ppu/cases.h is rendered from cases.tsv by the
# cellgov_ppu test console_cases and committed.
NAME=ppu_eqv_orc_zero_record
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
