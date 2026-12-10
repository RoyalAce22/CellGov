#!/bin/bash
# Build the spu_insert_control_forms microtest: what the SPU computes
# for the insertion-control instructions cbd, chd, cwd, cdd, cbx, chx,
# cwx and cdx.
NAME=spu_insert_control_forms
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
