#!/bin/bash
# Build the lv2_span_shm_buffers probe: system-call buffers across two 64 KiB segments mapped end to end.
NAME=lv2_span_shm_buffers
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
