#!/bin/bash
# Build the spu_constant_forms microtest: what the SPU computes for the
# constant-formation instructions ilh, ilhu, il, ila, iohl and fsmbi.
NAME=spu_constant_forms
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
