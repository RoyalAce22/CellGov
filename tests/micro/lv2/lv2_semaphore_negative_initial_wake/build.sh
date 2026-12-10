#!/bin/bash
# Build the lv2_semaphore_negative_initial_wake probe: whether a post wakes a parked waiter on a semaphore whose count is negative, and what count it leaves.
NAME=lv2_semaphore_negative_initial_wake
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
