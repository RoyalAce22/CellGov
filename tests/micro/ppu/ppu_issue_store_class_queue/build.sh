#!/bin/bash
# Build the ppu_issue_store_class_queue probe: whether a store miss that
# waits for a read-and-claim machine on its L2 congruence class holds the
# store misses behind it in the L2 store queue.
NAME=ppu_issue_store_class_queue
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
