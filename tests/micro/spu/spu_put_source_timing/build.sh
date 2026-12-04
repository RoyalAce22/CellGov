#!/bin/bash
# Build the spu_put_source_timing microtest: a hardware probe of when the
# MFC reads a put's local-store source, against SPU stores over it after
# the put issues.
NAME=spu_put_source_timing
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
