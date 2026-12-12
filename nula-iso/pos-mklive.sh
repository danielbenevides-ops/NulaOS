#!/bin/sh
# NulaOS: roda dentro do void-mklive (-x), com a raiz da ISO em $1.
# Copia o repositório local, liga o login automático da live e marca a ISO.
set -eu
R=${1:?falta a raiz}
: "${NULA_REPO:?o construir.sh exporta NULA_REPO}"

# repositório local do NulaOS dentro do sistema (as atualizações dos pacotes nula-* vêm dele)
mkdir -p "$R/opt/nula/repo" "$R/etc/xbps.d"
cp "$NULA_REPO"/*.xbps "$NULA_REPO"/*-repodata "$R/opt/nula/repo/"
echo "repository=/opt/nula/repo" >"$R/etc/xbps.d/20-nula.conf"

# pacotes que não vieram no build (ex.: Steam e 32 bits); o instalado baixa no 1º boot
if [ -s "${NULA_SEGUNDO:-}" ]; then
	mkdir -p "$R/etc/nula"; cp "$NULA_SEGUNDO" "$R/etc/nula/segundo-estagio.txt"
fi

# live: entra sozinho no niri com o usuário da live; depois do logout, tuigreet
G=_greeter
chroot "$R" getent passwd _greeter >/dev/null 2>&1 || G=greeter
cat >"$R/etc/nula/greetd.toml" <<T
# NulaOS live (o nula-instalar reescreve no sistema instalado)
[terminal]
vt = 7

[default_session]
command = "tuigreet --time --asterisks --greeting 'NulaOS live: rode sudo nula-instalar' --cmd nula-sessao"
user = "$G"

[initial_session]
command = "nula-sessao"
user = "anon"
T

cat >"$R/etc/issue" <<'I'

  ∅  NulaOS live  \r  (\l)
  Pra instalar: sudo nula-instalar   (usuário anon, senha voidlinux)

I
echo "NulaOS live $(date -u +%Y-%m-%d)" >"$R/etc/nula/versao-iso"
