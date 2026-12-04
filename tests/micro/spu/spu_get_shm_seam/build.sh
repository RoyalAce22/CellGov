#!/bin/bash
# Build the spu_get_shm_seam microtest: a hardware probe of an SPU
# thread's get across two 64 KiB shared-memory segments mapped end to end.
NAME=spu_get_shm_seam
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
