#!/bin/bash
# Build the lv2_error_codes_sync probe: the CellError codes the mutex, semaphore and memory calls give, one call apiece.
NAME=lv2_error_codes_sync
. "${COMMON:-/src/../common}/build_microtest.sh"
