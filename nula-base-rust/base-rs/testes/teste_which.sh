#!/bin/bash
# uso: teste_which.sh <which>   casos centrais (comuns ao GNU which e ao which do debianutils)
W=$1
D=$(mktemp -d); mkdir -p $D/b1 $D/b2; printf '#!/bin/sh\n' > $D/b1/x; cp $D/b1/x $D/b2/x; chmod +x $D/b1/x $D/b2/x; printf 'y' > $D/b1/naoexec; mkdir $D/b1/dir; chmod +x $D/b1/dir
P=$D/b1:$D/b2:/usr/bin
c(){ echo "== $*"; PATH=$P "$W" "$@" 2>/dev/null | sed "s#$D#D#g"; echo "rc=$?/${PIPESTATUS[0]}"; }
c x; c -a x; c ls; c naoexec; c dir; c nada; c x nada ls; c -a nada; c $D/b1/x; c ./x
cd $D/b1; c ./x
rm -rf $D
