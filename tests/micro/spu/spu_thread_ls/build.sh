#!/bin/bash
# Build the spu_thread_ls probe (sys_spu_thread_write_ls and
# sys_spu_thread_read_ls in each group state, for every size and the
# refused address, alignment and size forms).
NAME=spu_thread_ls
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
