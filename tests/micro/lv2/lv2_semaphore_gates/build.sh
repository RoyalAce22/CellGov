#!/bin/bash
# Build the lv2_semaphore_gates probe: the gates of sys_semaphore_create,
# get_value and post, and the sync creates given an attribute block that
# crosses into an unmapped page.
NAME=lv2_semaphore_gates
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
