#!/bin/bash
# Build the lv2_cond_pshared probe: which process-shared cond creates
# sys_cond_create accepts.
NAME=lv2_cond_pshared
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
