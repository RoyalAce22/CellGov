#!/bin/bash
# Build the lv2_user_memory_big_image probe: the user memory sizes a game process with an 8 MiB larger image reads, and how a container moves them.
NAME=lv2_user_memory_big_image
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
