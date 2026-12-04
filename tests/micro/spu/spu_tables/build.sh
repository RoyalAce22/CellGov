#!/bin/bash
# Build the spu_tables microtest: a hardware probe of the SPU channel
# counts, the mailbox capacities and the MFC commands that need no list,
# on a raw SPU.
NAME=spu_tables
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
