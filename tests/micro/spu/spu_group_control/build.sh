#!/bin/bash
# Build the spu_group_control probe (SPU thread-group terminate, a
# thread's exit status, and its argument replacement).
NAME=spu_group_control
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
