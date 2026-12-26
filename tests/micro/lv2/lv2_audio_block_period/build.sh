#!/bin/bash
# Build the lv2_audio_block_period probe: how often the audio hardware
# takes a block, measured through the firmware's audio library.
NAME=lv2_audio_block_period
PPU_LIBS="-laudio"
PRX_STUBS=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
