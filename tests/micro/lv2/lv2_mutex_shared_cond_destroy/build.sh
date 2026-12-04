#!/bin/bash
# Build the lv2_mutex_shared_cond_destroy probe: which cond binding makes
# sys_mutex_destroy refuse a mutex after the cond is destroyed.
NAME=lv2_mutex_shared_cond_destroy
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
