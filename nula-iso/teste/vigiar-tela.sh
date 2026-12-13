#!/bin/sh
# Olha a tela da VM de tempos em tempos (screendump pelo monitor do QEMU) e,
# se tiver tesseract, escreve o texto da tela no log (linhas "TELA> ").
# Assim dá pra ver GRUB, kernel e erros mesmo sem nada na serial.
# uso: vigiar-tela.sh <monitor.sock> <pasta> <pid do qemu> [intervalo]
SOCK=$1; DIR=$2; QP=$3; INT=${4:-120}
mkdir -p "$DIR"
n=0; ultimo=
while kill -0 "$QP" 2>/dev/null; do
	sleep "$INT"
	n=$((n+1))
	python3 - "$SOCK" "$DIR/t.ppm" <<'PY' 2>/dev/null || continue
import socket, sys, time
s = socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); time.sleep(0.3); s.recv(4096)
s.sendall(("screendump %s\n" % sys.argv[2]).encode()); time.sleep(2); s.close()
PY
	[ -s "$DIR/t.ppm" ] || continue
	command -v tesseract >/dev/null || continue
	txt=$(tesseract "$DIR/t.ppm" - 2>/dev/null | sed '/^[[:space:]]*$/d' | tail -25)
	[ "$txt" = "$ultimo" ] && { echo "TELA> ($(date +%T)) igual"; continue; }
	ultimo=$txt
	echo "TELA> ---- $(date +%T) (olhada $n)"
	echo "$txt" | sed 's/^/TELA> /'
	cp "$DIR/t.ppm" "$DIR/tela-$n.ppm"
done
