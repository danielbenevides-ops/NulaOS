#!/bin/sh
# NulaOS: constrói a ISO instalável (BIOS + UEFI) com o void-mklive.
#
#   sudo ./nula-iso/construir.sh [saida.iso]
#
# Precisa: um Void (ou chroot do Void) com xbps, git, cargo (só se for refazer
# o nula-gamer), acesso ao mirror do Void. Variáveis opcionais:
#   MIRROR=https://repo-default.voidlinux.org   MKLIVE=/caminho/void-mklive
#   TRABALHO=/tmp/nula-iso   SERIAL=1 (põe console=ttyS0 no boot, pra testar em VM)
set -eu
AQUI=$(cd "$(dirname "$0")" && pwd)
RAIZ=${AQUI%/*}
SAIDA=${1:-$PWD/NulaOS-$(date -u +%Y%m%d).iso}
case "$SAIDA" in /*) ;; *) SAIDA=$PWD/$SAIDA ;; esac
MIRROR=${MIRROR:-https://repo-default.voidlinux.org}
TRABALHO=${TRABALHO:-/tmp/nula-iso}
MKLIVE_COMMIT=92e580a90a5e806649f95b772650f03a598c9f35
VERSAO=$(cat "$AQUI/VERSAO")

[ "$(id -u)" = 0 ] || { echo "rode como root" >&2; exit 1; }
for c in xbps-install xbps-query xbps-create xbps-rindex git; do
	command -v "$c" >/dev/null || { echo "falta $c" >&2; exit 1; }
done
case "$TRABALHO" in ""|/) echo "TRABALHO inválido" >&2; exit 1 ;; esac
mkdir -p "$TRABALHO"

# 1. void-mklive fixo num commit conhecido
if [ -z "${MKLIVE:-}" ]; then
	MKLIVE=$TRABALHO/void-mklive
	if [ ! -d "$MKLIVE/.git" ]; then
		git clone -q https://github.com/void-linux/void-mklive "$MKLIVE"
	fi
	git -C "$MKLIVE" checkout -q "$MKLIVE_COMMIT"
fi

# 2. repositório local com os pacotes do NulaOS
REPO=$TRABALHO/repo
rm -rf "$REPO"; mkdir -p "$REPO"
cp "$AQUI"/repo/*.xbps "$REPO/"
# nula-base: os arquivos do NulaOS (instalador, sessão, login, configs)
B=$TRABALHO/nula-base-dest
rm -rf "$B"; cp -a "$AQUI/base" "$B"
( cd "$REPO" && xbps-create -A noarch -n "nula-base-${VERSAO}_1" \
	-s "NulaOS: instalador, sessão niri, login e configs padrão" \
	-l BSD-2-Clause -m dani -H https://github.com/danielbenevides-ops/NulaOS \
	-F "/etc/nula/greetd.toml" "$B" )
xbps-rindex -a "$REPO"/*.xbps
export NULA_REPO="$REPO"

# 3. repositórios do Void (com nonfree e multilib, pra Steam)
REPOS="-r $MIRROR/current -r $MIRROR/current/nonfree -r $MIRROR/current/multilib -r $MIRROR/current/multilib/nonfree -r $REPO"

# 4. confere a lista de pacotes antes de gastar tempo
PKGS= FALTA= FALTA_ESSENCIAL= ADIADOS=
RQ=
for r in $REPOS; do [ "$r" = -r ] || RQ="$RQ --repository=$r"; done
# shellcheck disable=SC2086
xbps-install -S $RQ -n xbps >/dev/null 2>&1 || true
for linha in $(sed -e 's/#.*//' "$AQUI/pacotes.txt"); do
	p=${linha#!}; p=${p#+}
	# shellcheck disable=SC2086
	if xbps-query -i $RQ -R "$p" >/dev/null 2>&1 || xbps-query $RQ -R "$p" >/dev/null 2>&1; then
		PKGS="$PKGS $p"
	else
		case $linha in
		!*) FALTA_ESSENCIAL="$FALTA_ESSENCIAL $p" ;;
		+*) if [ "${ADIAR:-1}" = 1 ]; then ADIADOS="$ADIADOS $p"; else FALTA_ESSENCIAL="$FALTA_ESSENCIAL $p"; fi ;;
		*) FALTA="$FALTA $p" ;;
		esac
	fi
done
[ -z "$FALTA" ] || echo "aviso: não estão no repositório (ficam de fora):$FALTA" >&2
[ -z "$FALTA_ESSENCIAL" ] || { echo "ERRO: faltam pacotes essenciais:$FALTA_ESSENCIAL" >&2; exit 1; }
[ -z "$ADIADOS" ] || echo "aviso: segundo estágio (o sistema instala no primeiro boot com internet):$ADIADOS" >&2
echo "$FALTA" >"$TRABALHO/faltando.txt"
echo "$ADIADOS" | tr ' ' '\n' | sed '/^$/d' >"$TRABALHO/segundo-estagio.txt"
export NULA_SEGUNDO="$TRABALHO/segundo-estagio.txt"

# repositório extra (nonfree/multilib) que o xbps não conseguiu sincronizar fica
# fora do mklive, pra não travar o build; o que vinha dele vai pro segundo estágio
REPOS_ISO="-r $MIRROR/current -r $REPO"
for u in "$MIRROR/current/nonfree" "$MIRROR/current/multilib" "$MIRROR/current/multilib/nonfree"; do
	n=$(xbps-query -i --repository="$u" -L 2>/dev/null | awk '{print $1; exit}')
	case $n in
	""|-*|0) echo "aviso: repositório $u não sincronizou, fica fora da ISO" >&2 ;;
	*) REPOS_ISO="$REPOS_ISO -r $u" ;;
	esac
done

# 5. ISO
CMDLINE="quiet"
[ "${SERIAL:-0}" = 1 ] && CMDLINE="console=ttyS0,115200 console=tty0"
SV="dbus elogind NetworkManager nula-greetd nula-auto"
case " $PKGS " in *" chrony "*) SV="$SV chronyd" ;; esac
cd "$MKLIVE"
# shellcheck disable=SC2086
./mklive.sh -a x86_64 $REPOS_ISO -c "$TRABALHO/cache" \
	-k br-abnt2 -l pt_BR.UTF-8 -T "NulaOS $VERSAO" -C "$CMDLINE" \
	-p "$PKGS" -S "$SV" -x "$AQUI/pos-mklive.sh" -o "$SAIDA"

# 6. garante o boot UEFI (o mklive novo já faz; o build-uefi.sh é o plano B)
if ! xorriso -indev "$SAIDA" -find / -name 'efiboot.img' 2>/dev/null | grep -q efiboot; then
	echo "ISO sem UEFI, acrescentando com build-uefi.sh"
	"$RAIZ/nula-rust/iso/build-uefi.sh" "$SAIDA" "$SAIDA.uefi" "$TRABALHO/uefi"
	mv "$SAIDA.uefi" "$SAIDA"
fi
( cd "$(dirname "$SAIDA")" && sha256sum "$(basename "$SAIDA")" >"$(basename "$SAIDA").sha256" )
echo "ISO pronta: $SAIDA ($(du -h "$SAIDA" | cut -f1))"
