#!/bin/bash
# Build the ppu_vadd_sub_sat probe: the saturating vector adds and
# subtracts and the SAT they leave. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vadd_sub_sat
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
