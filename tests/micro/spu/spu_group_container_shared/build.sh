#!/bin/bash
# Build the spu_group_container_shared probe: what a cooperating group
# takes from its memory container, and whether a container allocation
# leaves less of it for a group.
NAME=spu_group_container_shared
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
