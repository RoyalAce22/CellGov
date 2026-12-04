#!/bin/bash
# Build the spu_invalid_channel microtest: a hardware probe that runs
# illegal channel accesses on a raw SPU and reads back how it stopped,
# where it resumes and which interrupt status it latched.
NAME=spu_invalid_channel
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
