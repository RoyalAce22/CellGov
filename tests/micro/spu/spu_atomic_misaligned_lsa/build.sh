#!/bin/bash
# Build the spu_atomic_misaligned_lsa microtest (one SPU issues getllar,
# putllc and putlluc from local-store addresses off a line boundary).
NAME=spu_atomic_misaligned_lsa
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
