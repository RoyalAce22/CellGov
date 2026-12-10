#!/bin/bash
# Build the lv2_semaphore_refusals_wakes probe: which counts
# sys_semaphore_create refuses, what each semaphore call answers for an
# id that names no live semaphore, and how many parked waiters a post
# wakes.
NAME=lv2_semaphore_refusals_wakes
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
