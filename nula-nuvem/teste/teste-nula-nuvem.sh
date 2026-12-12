#!/bin/sh
# shellcheck disable=SC2016,SC2015
# Testa o script nula-nuvem com comandos falsos (tailscale, ip, curl, ss...).
# Roda em qualquer Linux, sem GPU e sem rede. Uso: sh teste/teste-nula-nuvem.sh [shell]
set -u
AQUI=$(cd "$(dirname "$0")" && pwd)
SCRIPT="$AQUI/../files/nula-nuvem"
SH="${1:-sh}"
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
mkdir -p "$T/bin" "$T/home" "$T/share"
cp "$AQUI/../files/sunshine.conf" "$AQUI/../files/apps.json" "$T/share/"

falso() { printf '#!/bin/sh\n%s\n' "$2" >"$T/bin/$1"; chmod +x "$T/bin/$1"; }

# tailscale falso: a saída do ping vem de $PING_SAIDA
falso tailscale 'case "$1" in
status) exit 0 ;;
ip) echo 100.101.102.103 ;;
ping) cat "$PING_SAIDA" ;;
up) exit 0 ;;
esac'
falso ip 'case "$*" in
"-4 route get 1.1.1.1") echo "1.1.1.1 via 192.168.0.1 dev wlan0 src 192.168.0.42 uid 1000" ;;
"-6 addr show scope global") [ -n "${V6:-}" ] && printf "    inet6 %s/64 scope global dynamic\n" "$V6" ;;
esac'
falso curl 'echo "${PUB:-}"'
falso pgrep 'exit 1'
falso ss 'case "$*" in *47990*) echo "LISTEN 0 4096 *:47990 *:*" ;; *47998*) echo "UNCONN 0 0 *:47998 *:*" ;; esac'
falso sunshine 'echo "SUNSHINE $*"'

PATH="$T/bin:$PATH"
HOME="$T/home"
XDG_CONFIG_HOME="$T/home/.config"
NULA_NUVEM_SHARE="$T/share"
export PATH HOME XDG_CONFIG_HOME NULA_NUVEM_SHARE

ok=0; falhou=0
confere() { # nome, texto esperado, saída
	if printf '%s' "$3" | grep -qF -- "$2"; then ok=$((ok + 1)); else
		falhou=$((falhou + 1)); printf 'FALHOU: %s\n  esperava: %s\n  veio:\n%s\n' "$1" "$2" "$3"; fi
}

# 1) caminho direto, tempos normais
cat >"$T/p1" <<'EOF'
pong from celular (100.90.1.2, 41641) via 177.10.20.30:41641 in 18ms
pong from celular (100.90.1.2, 41641) via 177.10.20.30:41641 in 22ms
pong from celular (100.90.1.2, 41641) via 177.10.20.30:41641 in 20ms
EOF
s=$(PING_SAIDA="$T/p1" "$SH" "$SCRIPT" teste celular 3)
confere "direto: média" "média 20.0" "$s"
confere "direto: jitter" "jitter 3.0" "$s"
confere "direto: caminho" "caminho: direto (177.10.20.30:41641)" "$s"
confere "direto: veredito" "veredito: bom" "$s"

# 2) só relay DERP de São Paulo
cat >"$T/p2" <<'EOF'
pong from celular (100.90.1.2) via DERP(sao) in 95ms
pong from celular (100.90.1.2) via DERP(sao) in 101ms
EOF
s=$(PING_SAIDA="$T/p2" "$SH" "$SCRIPT" teste celular 2)
confere "derp: caminho" "caminho: relay DERP(sao)" "$s"
confere "derp: veredito" "veredito: ruim" "$s"

# 3) rede de casa: "0s" (menos de 0,5 ms) e um pico de "1.2s"
cat >"$T/p3" <<'EOF'
pong from pc (100.90.1.3) via [2804:abcd::5]:41641 in 0s
pong from pc (100.90.1.3) via [2804:abcd::5]:41641 in 0s
pong from pc (100.90.1.3) via [2804:abcd::5]:41641 in 1.2s
EOF
s=$(PING_SAIDA="$T/p3" "$SH" "$SCRIPT" teste pc 3)
confere "unidades: máx" "máx 1200.0" "$s"
confere "unidades: mín" "mín 0.0" "$s"
confere "ipv6: caminho" "caminho: direto ([2804:abcd::5]:41641)" "$s"

# 4) relay por UDP num aparelho próprio
printf 'pong from pc (100.90.1.3) via peer-relay(100.90.1.9:7777) in 30ms\n' >"$T/p4"
s=$(PING_SAIDA="$T/p4" "$SH" "$SCRIPT" teste pc 1)
confere "peer-relay" "aceitável" "$s"
confere "peer-relay veredito" "veredito: bom" "$s"

# 5) sem resposta
: >"$T/p5"
s=$(PING_SAIDA="$T/p5" "$SH" "$SCRIPT" teste pc 1)
confere "sem resposta" "sem resposta" "$s"

# 6) CGNAT detectado + IPv6 presente
s=$(PUB=100.72.3.4 V6=2804:14c:abcd::10 "$SH" "$SCRIPT" cgnat)
confere "cgnat: detecta" "CGNAT confirmado" "$s"
confere "cgnat: ipv6" "IPv6 global: sim (2804:14c:abcd::10)" "$s"
confere "cgnat: lan" "192.168.0.42" "$s"

# 7) IP público normal, sem IPv6
s=$(PUB=187.50.60.70 V6='' "$SH" "$SCRIPT" cgnat)
if printf '%s' "$s" | grep -q "CGNAT confirmado"; then falhou=$((falhou + 1)); echo "FALHOU: falso CGNAT"; else ok=$((ok + 1)); fi
confere "sem ipv6" "IPv6 global: não" "$s"

# 8) ligar copia a config e chama o sunshine com ela
s=$("$SH" "$SCRIPT" ligar 2>&1)
confere "ligar: copia conf" "copiei sunshine.conf" "$s"
confere "ligar: chama sunshine" "SUNSHINE $T/home/.config/sunshine/sunshine.conf" "$s"
[ -f "$T/home/.config/sunshine/apps.json" ] && ok=$((ok + 1)) || { falhou=$((falhou + 1)); echo "FALHOU: apps.json"; }

# 9) estado
s=$("$SH" "$SCRIPT" estado)
confere "estado: tailscale" "Tailscale: ligado (100.101.102.103)" "$s"
confere "estado: portas" "47990/tcp 47998/udp" "$s"

# 10) comando errado sai com 2
"$SH" "$SCRIPT" voar >/dev/null 2>&1
[ $? -eq 2 ] && ok=$((ok + 1)) || { falhou=$((falhou + 1)); echo "FALHOU: código de saída"; }

echo "nula-nuvem ($SH): $ok ok, $falhou falharam"
[ "$falhou" -eq 0 ]
