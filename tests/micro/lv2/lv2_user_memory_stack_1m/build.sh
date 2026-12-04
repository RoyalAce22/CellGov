#!/bin/bash
# Build the lv2_user_memory_stack_1m probe: the user memory sizes a game process with a 1 MiB primary stack reads, and how a container moves them.
NAME=lv2_user_memory_stack_1m
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
