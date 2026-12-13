#!/bin/bash
# uso: runvm.sh DIR cmd args...   (roda dentro de unshare -m com /proc falso de DIR e o shim do sleep)
D=$1; shift
for f in stat vmstat meminfo uptime diskstats slabinfo; do cat $D/init/$f > $D/$f; done
rm -f $D/sleeps
exec unshare -m bash -c 'D=$1; shift; for f in stat vmstat meminfo uptime diskstats slabinfo; do mount --bind $D/$f /proc/$f; done; LD_PRELOAD=/tmp/vmshim.so VF_DIR=$D "$@"; echo "rc=$?"' _ $D "$@"
