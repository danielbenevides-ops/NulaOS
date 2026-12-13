#!/bin/bash
# Liga o perfil C Nula num void-packages: aplicar.sh /caminho/void-packages
# Copia perfil-c.sh pra common/nula/ e põe uma linha no setup_pkg. Idempotente.
set -e
VP=${1:?uso: aplicar.sh /caminho/void-packages}
AQUI=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$VP/common/nula"
cp "$AQUI/perfil-c.sh" "$VP/common/nula/perfil-c.sh"
C="$VP/common/xbps-src/shutils/common.sh"
if ! grep -q 'nula/perfil-c.sh' "$C"; then
	grep -q '# Setup some specific package vars.' "$C" || { echo "aplicar.sh: não achei o ponto do gancho em $C" >&2; exit 1; }
	sed -i 's|^\(\s*\)# Setup some specific package vars\.|\1# NulaOS: perfil C (etc/nula-c.conf)\n\1source_file ${XBPS_COMMONDIR}/nula/perfil-c.sh\n\n&|' "$C"
fi
grep -n -A1 'NulaOS: perfil C' "$C"
