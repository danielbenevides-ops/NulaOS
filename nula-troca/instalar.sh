#!/bin/sh
# instalar.sh — põe a troca rápida Nula ⇄ Windows (nula-troca) num NulaOS já
# instalado. Faz o mesmo que o pacote srcpkgs/nula-troca, sem precisar do
# xbps-src:
#
#   1. instala as dependências pelo xbps;
#   2. baixa o shim assinado pela Microsoft (pacote do Ubuntu) e confere o
#      sha256 antes de usar;
#   3. copia nula-windows, nula-sb, nula-transicao (animação do ∅), os ganchos do zzz e do kernel e os
#      arquivos pro Windows.
#
# NÃO mexe em Secure Boot, firmware, chaves ou partições. Esses passos são seus,
# depois, com o nula-sb (veja o fim deste script ou o README.md).
#
# uso: sudo sh instalar.sh            instala
#      sudo sh instalar.sh --remover  tira os arquivos que ele pôs
#      sh instalar.sh --simular       mostra o que faria, sem mudar nada
set -eu

AQUI=$(cd "$(dirname "$0")" && pwd)
RAIZ=${NULA_RAIZ:-}                 # só pra teste: instala numa pasta
SHIM_URL=http://archive.ubuntu.com/ubuntu/pool/main/s/shim-signed/shim-signed_1.58+15.8-0ubuntu1_amd64.deb
SHIM_SHA=ba9b5d80e5d886c30664f2bebfb5c2fcce3b9b40f16fc46cba49c19a91c8059c
DEPS="efibootmgr mokutil sbsigntool ukify systemd-boot-efistub openssl btrfs-progs binutils xz curl"

ARQUIVOS="
usr/bin/nula-windows
usr/bin/nula-sb
usr/bin/nula-transicao
usr/share/nula/shim/shimx64.efi
usr/share/nula/shim/mmx64.efi
etc/kernel.d/post-install/60-nula-sb
etc/zzz.d/suspend/50-nula-hibernar
etc/zzz.d/resume/50-nula-hibernar
usr/share/nula/windows/Voltar-pro-Nula.cmd
usr/share/nula/windows/voltar-pro-nula.ps1
usr/share/doc/nula-troca/README.md
"

erro() { printf 'nula-troca: %s\n' "$*" >&2; exit 1; }
diz() { printf '==> %s\n' "$*"; }

SIMULAR=0
case "${1:-}" in
	--simular|-n) SIMULAR=1 ;;
	--remover)
		[ -n "$RAIZ" ] || [ "$(id -u)" = 0 ] || erro "rode com sudo"
		for f in $ARQUIVOS; do
			[ -e "$RAIZ/$f" ] && { rm -f "$RAIZ/$f"; diz "tirei /$f"; }
		done
		rmdir "$RAIZ/usr/share/nula/shim" "$RAIZ/usr/share/nula/windows" \
			"$RAIZ/usr/share/doc/nula-troca" 2>/dev/null || true
		diz "Pronto. As dependências do xbps ficaram; a chave em /etc/nula/sb também (apague à mão se quiser)."
		exit 0 ;;
	-h|--ajuda) sed -n '2,17p' "$0"; exit 0 ;;
	'') ;;
	*) erro "opção desconhecida: $1 (use --ajuda)" ;;
esac

# --- conferências -----------------------------------------------------------
for f in bin/nula-windows bin/nula-sb bin/nula-transicao windows/Voltar-pro-Nula.cmd \
	srcpkgs/nula-troca/files/60-nula-sb \
	srcpkgs/nula-troca/files/zzz/suspend-50-nula-hibernar \
	srcpkgs/nula-troca/files/zzz/resume-50-nula-hibernar; do
	[ -e "$AQUI/$f" ] || erro "falta $f do lado do instalar.sh (baixe a pasta nula-troca inteira)"
done
if [ -z "$RAIZ" ]; then
	[ "$(uname -m)" = x86_64 ] || erro "só funciona em x86_64"
	[ -d /sys/firmware/efi ] || erro "o PC ligou em modo legado (BIOS); a troca precisa de UEFI"
	command -v xbps-install >/dev/null || erro "isso é pro NulaOS (Void); não achei o xbps-install"
	[ "$SIMULAR" = 1 ] || [ "$(id -u)" = 0 ] || erro "rode com sudo: sudo sh $0"
fi

if [ "$SIMULAR" = 1 ]; then
	diz "instalaria pelo xbps: $DEPS"
	diz "baixaria o shim de $SHIM_URL (sha256 $SHIM_SHA)"
	for f in $ARQUIVOS; do diz "poria /$f"; done
	exit 0
fi

# --- 1. dependências --------------------------------------------------------
if [ -z "$RAIZ" ]; then
	diz "Instalando dependências: $DEPS"
	# shellcheck disable=SC2086 # DEPS é lista de pacotes, tem que separar
	xbps-install -Sy $DEPS
fi

# --- 2. shim ---------------------------------------------------------------
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
if [ -n "${NULA_SHIM_DEB:-}" ]; then
	cp "$NULA_SHIM_DEB" "$TMP/shim.deb"
else
	diz "Baixando o shim assinado pela Microsoft (Ubuntu shim-signed 15.8)"
	curl -fL --retry 3 -o "$TMP/shim.deb" "$SHIM_URL" || erro "não consegui baixar o shim; confira a internet e rode de novo"
fi
got=$(sha256sum "$TMP/shim.deb" | cut -d' ' -f1)
[ "$got" = "$SHIM_SHA" ] || erro "o shim baixado não bate com o sha256 esperado; não instalei nada"
mkdir "$TMP/x"
( cd "$TMP/x" && ar x ../shim.deb && tar -xf data.tar.* ) || erro "não consegui abrir o pacote do shim"
[ -e "$TMP/x/usr/lib/shim/shimx64.efi.signed.latest" ] || erro "o pacote do shim não tem shimx64.efi.signed.latest"
[ -e "$TMP/x/usr/lib/shim/mmx64.efi" ] || erro "o pacote do shim não tem mmx64.efi"

# --- 3. arquivos -----------------------------------------------------------
diz "Copiando os arquivos"
F=$AQUI/srcpkgs/nula-troca/files
install -Dm755 "$AQUI/bin/nula-windows" "$RAIZ/usr/bin/nula-windows"
install -Dm755 "$AQUI/bin/nula-sb" "$RAIZ/usr/bin/nula-sb"
install -Dm755 "$AQUI/bin/nula-transicao" "$RAIZ/usr/bin/nula-transicao"
install -Dm644 "$TMP/x/usr/lib/shim/shimx64.efi.signed.latest" "$RAIZ/usr/share/nula/shim/shimx64.efi"
install -Dm644 "$TMP/x/usr/lib/shim/mmx64.efi" "$RAIZ/usr/share/nula/shim/mmx64.efi"
install -Dm755 "$F/60-nula-sb" "$RAIZ/etc/kernel.d/post-install/60-nula-sb"
install -Dm755 "$F/zzz/suspend-50-nula-hibernar" "$RAIZ/etc/zzz.d/suspend/50-nula-hibernar"
install -Dm755 "$F/zzz/resume-50-nula-hibernar" "$RAIZ/etc/zzz.d/resume/50-nula-hibernar"
install -Dm644 "$AQUI/windows/Voltar-pro-Nula.cmd" "$RAIZ/usr/share/nula/windows/Voltar-pro-Nula.cmd"
install -Dm644 "$AQUI/windows/voltar-pro-nula.ps1" "$RAIZ/usr/share/nula/windows/voltar-pro-nula.ps1"
install -Dm644 "$AQUI/README.md" "$RAIZ/usr/share/doc/nula-troca/README.md"

cat <<'FIM'

Pronto, a troca rápida está instalada. Nada no Secure Boot nem no firmware
mudou ainda. Os próximos passos são seus, um de cada vez:

  1. sudo nula-sb chave && sudo nula-sb inscrever   (escolha uma senha curta)
  2. sudo nula-sb hibernacao                       (swapfile do tamanho da RAM)
  3. sudo nula-sb montar && sudo nula-sb entrada
  4. Reinicie. Na tela azul do MokManager: Enroll MOK, Continue, Yes, a senha.
  5. Na BIOS: Secure Boot ligado com as chaves de fábrica, fTPM ligado.
  6. sudo nula-windows --checar   e depois   sudo nula-windows
  7. No Windows: copie /usr/share/nula/windows/ e use o Voltar-pro-Nula.cmd.

Detalhes e cuidados: /usr/share/doc/nula-troca/README.md
Pra desfazer os arquivos: sudo sh instalar.sh --remover
FIM
