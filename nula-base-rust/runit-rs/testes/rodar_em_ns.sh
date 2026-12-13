#!/bin/bash
# roda "$@" num namespace de PID+mount, com /etc /dev /run /var/log em overlay (escritas vão pra /tmp/rn-ov-*)
O=$(mktemp -d /tmp/rn-ov-XXXX)
export O
exec unshare --pid --fork --mount --mount-proc --propagation private bash -c '
for d in /etc /dev /run /var/log; do n=$(echo $d | tr / _); mkdir -p $O/$n/u $O/$n/w
  mount -t overlay overlay -o lowerdir=$d,upperdir=$O/$n/u,workdir=$O/$n/w $d || { echo "overlay $d falhou"; exit 99; }; done
mount -t devpts -o newinstance devpts /dev/pts 2>/dev/null
touch /run/utmp /var/log/wtmp; export TMPDIR=/tmp
exec "$@"' ns "$@"
