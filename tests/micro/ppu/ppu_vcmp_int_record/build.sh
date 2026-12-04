#!/bin/bash
# Build the ppu_vcmp_int_record probe: the nine integer vector compares
# in their recording form. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vcmp_int_record
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
