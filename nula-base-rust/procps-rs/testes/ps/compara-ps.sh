#!/bin/bash
# Compara o ps do procps-ng (C) com o nula-procps (Rust) num pid namespace com processos controlados.
# Uso: compara-ps.sh PS_C PS_RUST   (os dois são copiados/ligados como "ps" em pastas próprias)
set -e
T=$(cd "$(dirname "$0")" && pwd); C="$1"; R="$2"
W=$(mktemp -d -p /dev/shm); mkdir -p "$W/c" "$W/r" "$W/fx"
cp "$C" "$W/c/ps"; ln -s "$(readlink -f "$R")" "$W/r/ps"
python3 -I "$T/casos.py" > "$W/casos"
unshare -p -f --mount-proc bash -c '
  W="$1"; T="$2"
  python3 -I "$T/../fixture.py" "$W/fx" & F=$!
  python3 -I "$T/extras.py" "$W/fx" & X=$!
  for i in $(seq 100); do [ -e "$W/fx/ready" ] && [ -e "$W/fx/extras-ok" ] && break; sleep 0.1; done
  python3 -I "$T/roda.py" "$W/c" "$W/r" "$W/casos"
  # de novo com terminal de controle (ps | grep num terminal): muda a seleção padrão e o "+" do STAT
  script -qec "python3 -I $T/roda.py $W/c $W/r $W/casos tty" /dev/null | tr -d "\r"
  kill $F $X; wait 2>/dev/null
' x "$W" "$T"
rm -r -- "$W"
