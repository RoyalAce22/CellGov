#!/bin/bash
# Build the lv2_mutex_cond_rwlock_rows probe: the lwmutex, mutex, cond and rwlock answers the behavior table marks unestablished: lwmutex ids, rwlock destroy, a contended trylock, cond signal while the mutex is held, signal_all and signal_to.
NAME=lv2_mutex_cond_rwlock_rows
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
