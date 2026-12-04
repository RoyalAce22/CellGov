#!/bin/bash
# Build the spu_group_container_coop probe: whether a cooperating group
# takes one local store's memory from its container or none.
NAME=spu_group_container_coop
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
