#!/bin/bash
# 3 rodadas de cada: libz do sistema, zlib-rs baseline, zlib-rs perfil Nula (mesmo binario via LD_LIBRARY_PATH)
# + binario linkado direto na zlib-rs Nula (zrt-rs).
D=/home/user/build/integra/data/zdata100.bin
Z=/home/user/build/integra/zlibtest
T=/home/user/build/integra/target
for i in 1 2 3; do
  echo "### rodada $i sistema";        $Z/zrt-sys $D /tmp/zb-sys
  echo "### rodada $i zlib-rs-base";   LD_LIBRARY_PATH=$T/zlib-base/release $Z/zrt-sys $D /tmp/zb-base
  echo "### rodada $i zlib-rs-nula";   LD_LIBRARY_PATH=$T/zlib-nula/release $Z/zrt-sys $D /tmp/zb-nula
  echo "### rodada $i zlib-rs-nula-linkdireto"; $Z/zrt-rs $D /tmp/zb-direct
done
sha256sum $D /tmp/zb-*.out
rm -f /tmp/zb-*
