#!/bin/bash
# Build the spu_group_priority probe: the priority SPU thread-group
# create accepts, and what set_priority and get_priority answer for each
# group type.
NAME=spu_group_priority
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
