#!/bin/bash
# Build the spu_list_ordered_read microtest: a hardware probe of when an
# MFC list get reads its list elements, against a get queued just before
# it in its tag group that brings them into local store.
NAME=spu_list_ordered_read
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
