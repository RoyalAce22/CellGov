#!/bin/bash
# Build the spu_group_join_null probe (SPU thread-group join with a
# NULL cause or status pointer).
NAME=spu_group_join_null
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
