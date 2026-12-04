#!/bin/bash
# Build the lv2_cond_create_gates probe: sys_cond_create with a null attribute pointer, a null id pointer and a stale mutex id.
NAME=lv2_cond_create_gates
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
