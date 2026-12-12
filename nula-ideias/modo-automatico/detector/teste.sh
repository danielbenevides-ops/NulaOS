#!/bin/sh
# Teste do nula-auto-detector com jogos de mentira (precisa de root).
# Uso: sh teste.sh /caminho/do/binario
set -e
B=${1:-./target/release/nula-auto-detector}
T=$(mktemp -d)
cp /bin/sleep "$T/Jogo.exe"; cp /bin/sleep "$T/Rapido.exe"; cp /bin/bash "$T/reaper"; cp "$(command -v perl)" "$T/wine64-preload"
cd "$T"
"$B" --confirmar 1500 --espera 2 > log.txt 2>&1 & D=$!; sleep 1
./Rapido.exe 0.4; sleep 0.5                                   # .exe que fecha rápido: tem que ser ignorado
./Jogo.exe 3; sleep 3                                         # .exe de jogo
./reaper -c 'sleep 2.5' SteamLaunch AppId=570; sleep 3        # Steam (reaper SteamLaunch)
./wine64-preload -e '$0="C:\\Games\\Cyberpunk 2077\\bin\\x64\\Cyberpunk2077.exe"; sleep 2.5'; sleep 3  # Wine trocando o nome (evento COMM)
kill -INT $D; wait $D 2>/dev/null || true
cat log.txt
# parado 60 s:      "$B" --medir 60
# rajada de exec:   "$B" --medir 30 & timeout 30 sh -c 'while :; do /bin/true; done'
# custo de polling: "$B" --bench-varredura 200
