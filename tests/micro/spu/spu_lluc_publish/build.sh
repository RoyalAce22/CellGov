#!/bin/bash
# Build the spu_lluc_publish microtest (two SPUs of one group; one
# publishes a lock line over the other's reservation).
NAME=spu_lluc_publish
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
