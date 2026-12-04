#!/bin/bash
# Build the spu_put_source_progress microtest: a hardware probe of whether the
# MFC reads a large put's local-store source at once or front to back.
NAME=spu_put_source_progress
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
