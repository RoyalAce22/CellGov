#!/bin/bash
# Build the spu_group_init_limits probe: SPU thread group and
# initialize limits, with images built by hand from a flattened blob.
NAME=spu_group_init_limits
SPU=c
SPU_EMBED=blob
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
