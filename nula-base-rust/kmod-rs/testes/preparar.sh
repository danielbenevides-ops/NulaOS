#!/bin/bash
# Monta os dados dos testes em /tmp (rodar como root, uma vez):
#   /tmp/km-deb      os .deb de módulos do kernel 6.8.0-31 do Ubuntu (apt download)
#   /tmp/km-mods     os .deb extraídos (só lidos como dados, nada é carregado)
#   /tmp/raiz-teste  raiz falsa: boot/System.map + lib/modules/6.8.0-31-generic com índices do depmod em C
#   /tmp/km-rss/rss  ajudante que mede o pico de memória (testes/rss.c)
set -eu
T=$(cd "$(dirname "$0")" && pwd)
V=6.8.0-31-generic
mkdir -p /tmp/km-deb /tmp/km-mods /tmp/km-rss
(cd /tmp/km-deb && apt-get download linux-modules-$V linux-modules-extra-$V)
for d in /tmp/km-deb/*.deb; do dpkg-deb -x "$d" /tmp/km-mods; done
rm -rf /tmp/raiz-teste && mkdir -p /tmp/raiz-teste/lib/modules
cp -al /tmp/km-mods/boot /tmp/raiz-teste/boot
cp -al /tmp/km-mods/lib/modules/$V /tmp/raiz-teste/lib/modules/$V
/sbin/depmod -b /tmp/raiz-teste -F /tmp/raiz-teste/boot/System.map-$V $V
cc -O2 -static -o /tmp/km-rss/rss "$T/rss.c"
apt-get install -y hyperfine >/dev/null 2>&1 || true
echo pronto
