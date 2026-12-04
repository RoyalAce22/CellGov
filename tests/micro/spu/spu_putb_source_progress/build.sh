#!/bin/bash
# Build the spu_putb_source_progress microtest: a hardware probe of whether the
# MFC reads a large put-with-barrier's local-store source at once or front to
# back.
NAME=spu_putb_source_progress
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
