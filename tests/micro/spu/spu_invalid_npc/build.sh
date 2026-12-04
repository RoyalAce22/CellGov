#!/bin/bash
# Build the spu_invalid_npc microtest: a hardware probe that runs invalid
# SPU words in four pipeline arrangements on a raw SPU and reads back
# where the SPU resumes and which neighbouring instruction ran.
NAME=spu_invalid_npc
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
