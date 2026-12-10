#!/bin/bash
# Build the lv2_semaphore_negative_initial probe: the count a semaphore created with a negative initial count holds, and how trywait, a timed wait and post move it.
NAME=lv2_semaphore_negative_initial
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
