#!/bin/bash
# Build the spu_group_container probe: the memory an SPU thread group
# takes from the memory container its attribute names.
NAME=spu_group_container
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
