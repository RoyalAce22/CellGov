#!/bin/bash
# Build the ppu_cond_branch_forms probe: the relative PPU branches b and
# bl, and bc on one Condition Register bit over every pattern of the
# tested field, three fields and the three static hint forms.
# The probe has no C of its own: ppu/cases.h is rendered from cases.tsv
# by the cellgov_ppu test console_cases and committed, and the driver
# builds common/cases/main.c against it.
NAME=ppu_cond_branch_forms
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
