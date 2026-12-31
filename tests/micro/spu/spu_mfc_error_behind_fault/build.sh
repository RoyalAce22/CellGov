#!/bin/bash
# Build the spu_mfc_error_behind_fault microtest: a hardware probe of an
# MFC command with bad parameters behind another command of the same MFC.
NAME=spu_mfc_error_behind_fault
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
