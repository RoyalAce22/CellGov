#!/bin/bash
# Build the spu_list_ordering_forms microtest: a hardware probe of which
# MFC ordering forms make a list command, or a command after one, wait for
# a get queued just before it that brings its list into local store.
NAME=spu_list_ordering_forms
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
