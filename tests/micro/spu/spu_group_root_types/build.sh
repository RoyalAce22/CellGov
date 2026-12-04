#!/bin/bash
# Build the spu_group_root_types probe: the root-only SPU thread-group
# types group create takes from a process with root permission.
NAME=spu_group_root_types
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
