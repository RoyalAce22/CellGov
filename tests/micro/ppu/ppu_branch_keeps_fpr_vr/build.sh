#!/bin/bash
# Build the ppu_branch_keeps_fpr_vr probe: whether a taken branch keeps
# the FPRs, the VRs and the FPSCR. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_branch_keeps_fpr_vr
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
