#!/bin/bash
# Build the spu_ls_alias microtest (two SPUs of one group, one putting
# into the other's local store through the SPU thread window).
NAME=spu_ls_alias
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
