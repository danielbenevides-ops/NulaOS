#!/usr/bin/env bash
# xbps-e2e.sh — teste ponta-a-ponta das ferramentas XBPS (NulaOS)
#
# Uso:   ./xbps-e2e.sh <dir-com-os-binarios> [dir-de-trabalho]
# Ex.:   ./xbps-e2e.sh /home/user/build/xbps/release
#        LD_LIBRARY_PATH=/opt/xbps/lib ./xbps-e2e.sh /opt/xbps/bin   # xbps em C, p/ comparar
#
# Usa SÓ os binários do diretório passado (xbps-create, xbps-rindex,
# xbps-install, xbps-query, xbps-pkgdb, xbps-remove, xbps-uhelper,
# xbps-dgraph). Cria 3 pacotes minúsculos (libb <- liba <- app), indexa num
# repo local, instala num rootdir vazio, consulta, verifica, remove e confere
# que os arquivos sumiram. Cada passo vira PASS/FAIL; a saída de cada comando
# fica em <workdir>/logs/. Sai com 0 só se todos os passos passarem.
#
# Precisa rodar como root (ou com fakeroot) porque o install grava owner/mode.

set -u

BIN=${1:?uso: $0 <dir-com-os-binarios> [dir-de-trabalho]}
BIN=$(cd "$BIN" && pwd)
WORK=${2:-$(mktemp -d /tmp/xbps-e2e.XXXXXX)}
mkdir -p "$WORK"
WORK=$(cd "$WORK" && pwd)
ARCH=${XBPS_TARGET_ARCH:-$(uname -m)}

D=$WORK/destdir; REPO=$WORK/repo; ROOT=$WORK/root; LOG=$WORK/logs
rm -rf "$D" "$REPO" "$ROOT" "$LOG"
mkdir -p "$D" "$REPO" "$ROOT" "$LOG"

PASS=0; FAIL=0; RESULTS=()
n=0
# run <nome> <comando...>  -> grava saída e exit code
run() {
    local name=$1; shift
    n=$((n + 1))
    local f; f=$(printf '%s/%02d-%s.log' "$LOG" "$n" "$name")
    { echo "\$ $*"; "$@"; } >"$f" 2>&1
    local rc=$?
    echo "[exit $rc]" >>"$f"
    LAST_LOG=$f; LAST_RC=$rc
    return $rc
}
# check <nome> <condição-em-bash> <descrição>
check() {
    local name=$1 cond=$2 desc=$3
    if eval "$cond"; then
        PASS=$((PASS + 1)); RESULTS+=("PASS  $name — $desc")
    else
        FAIL=$((FAIL + 1)); RESULTS+=("FAIL  $name — $desc (log: ${LAST_LOG:-n/a})")
    fi
}
has()  { grep -q  -e "$1" "$LAST_LOG"; }
hasi() { grep -qi -e "$1" "$LAST_LOG"; }

X() { echo "$BIN/xbps-$1"; }

for t in create rindex install query pkgdb remove uhelper dgraph; do
    [ -x "$(X $t)" ] || { echo "faltando binário: $(X $t)"; exit 2; }
done

echo "binários: $BIN"
echo "trabalho: $WORK  (arch: $ARCH)"

# ---------------------------------------------------------------- pacotes
mkdir -p "$D/libb/usr/lib" \
         "$D/liba/usr/lib" "$D/liba/usr/share/liba" \
         "$D/app/usr/bin" "$D/app/etc"
echo "libb payload" >"$D/libb/usr/lib/libb.so.1"
echo "liba payload" >"$D/liba/usr/lib/liba.so.1"
ln -s liba.so.1 "$D/liba/usr/lib/liba.so"
echo "dados da liba" >"$D/liba/usr/share/liba/a.txt"
printf '#!/bin/sh\necho app\n' >"$D/app/usr/bin/app"; chmod 755 "$D/app/usr/bin/app"
echo "cfg=1" >"$D/app/etc/app.conf"

cd "$REPO" || exit 2
run create-libb "$(X create)" -A "$ARCH" -n libb-0.5_1 -s "test lib B" "$D/libb"
check create-libb '[ $LAST_RC -eq 0 ] && [ -f libb-0.5_1.$ARCH.xbps ]' "xbps-create libb-0.5_1"
run create-liba "$(X create)" -A "$ARCH" -n liba-1.0_1 -s "test lib A" -D "libb>=0.5_1" "$D/liba"
check create-liba '[ $LAST_RC -eq 0 ] && [ -f liba-1.0_1.$ARCH.xbps ]' "xbps-create liba-1.0_1 (dep libb>=0.5_1)"
run create-app "$(X create)" -A "$ARCH" -n app-2.0_1 -s "test app" -D "liba>=1.0_1" -F "/etc/app.conf" "$D/app"
check create-app '[ $LAST_RC -eq 0 ] && [ -f app-2.0_1.$ARCH.xbps ]' "xbps-create app-2.0_1 (dep liba>=1.0_1, conf_file)"
cd "$WORK" || exit 2

# ---------------------------------------------------------------- índice
run rindex "$(X rindex)" -a "$REPO"/*.xbps
check rindex '[ $LAST_RC -eq 0 ] && [ -f "$REPO/$ARCH-repodata" ]' "xbps-rindex -a gera $ARCH-repodata"
run rindex-again "$(X rindex)" -a "$REPO"/*.xbps
check rindex-again '[ $LAST_RC -eq 0 ]' "xbps-rindex -a de novo (já registrados) não falha"
run query-repo "$(X query)" -R --repository="$REPO" -s ''
check query-repo '[ $LAST_RC -eq 0 ] && has app-2.0_1 && has liba-1.0_1 && has libb-0.5_1' "xbps-query --repository -s lista os 3 pacotes do índice"

# ---------------------------------------------------------------- install
run install "$(X install)" -r "$ROOT" -R "$REPO" -y app
check install '[ $LAST_RC -eq 0 ]' "xbps-install -r ROOT -R REPO -y app (exit 0)"
check install-files '[ -x "$ROOT/usr/bin/app" ] && [ -f "$ROOT/usr/lib/liba.so.1" ] && [ -L "$ROOT/usr/lib/liba.so" ] && [ -f "$ROOT/usr/lib/libb.so.1" ] && [ -f "$ROOT/etc/app.conf" ]' "arquivos dos 3 pacotes extraídos (inclui symlink e conf)"
check install-content '[ "$(cat "$ROOT/usr/share/liba/a.txt" 2>/dev/null)" = "dados da liba" ]' "conteúdo do arquivo extraído confere"
check install-pkgdb '[ -f "$ROOT/var/db/xbps/pkgdb-0.38.plist" ]' "pkgdb-0.38.plist criado"

# ---------------------------------------------------------------- query
run query-list "$(X query)" -r "$ROOT" -l
check query-list '[ $LAST_RC -eq 0 ] && has "ii app-2.0_1" && has "ii liba-1.0_1" && has "ii libb-0.5_1"' "xbps-query -l mostra os 3 como ii"
run query-files "$(X query)" -r "$ROOT" -f liba
check query-files '[ $LAST_RC -eq 0 ] && has /usr/lib/liba.so.1 && has /usr/share/liba/a.txt && has "/usr/lib/liba.so -> "' "xbps-query -f liba lista arquivos + symlink"
run query-deps "$(X query)" -r "$ROOT" -x app
check query-deps '[ $LAST_RC -eq 0 ] && has "liba>=1.0_1"' "xbps-query -x app mostra liba>=1.0_1"
run query-revdeps "$(X query)" -r "$ROOT" -X liba
check query-revdeps '[ $LAST_RC -eq 0 ] && has app-2.0_1' "xbps-query -X liba mostra app-2.0_1"
run query-show "$(X query)" -r "$ROOT" -S app
check query-show '[ $LAST_RC -eq 0 ] && has "pkgver: app-2.0_1" && has "state: installed"' "xbps-query -S app (pkgver/state)"
run query-ownedby "$(X query)" -r "$ROOT" -o /usr/bin/app
check query-ownedby '[ $LAST_RC -eq 0 ] && has app-2.0_1' "xbps-query -o /usr/bin/app"

# ---------------------------------------------------------------- pkgdb
run pkgdb "$(X pkgdb)" -r "$ROOT" -a
check pkgdb '[ $LAST_RC -eq 0 ] && ! has ERROR' "xbps-pkgdb -a sem erros numa instalação limpa"
if [ -f "$ROOT/usr/share/liba/a.txt" ]; then
    cp -p "$ROOT/usr/share/liba/a.txt" "$WORK/a.txt.bak"
    echo "corrompido" >"$ROOT/usr/share/liba/a.txt"
    run pkgdb-corrupt "$(X pkgdb)" -r "$ROOT" -a
    check pkgdb-corrupt '[ $LAST_RC -ne 0 ] && hasi "hash\|mismatch\|modified"' "xbps-pkgdb -a detecta arquivo modificado (exit != 0)"
    cp -p "$WORK/a.txt.bak" "$ROOT/usr/share/liba/a.txt"
else
    LAST_LOG=n/a; check pkgdb-corrupt 'false' "xbps-pkgdb -a detecta arquivo modificado (pulado: nada instalado)"
fi

# ---------------------------------------------------------------- dgraph
run dgraph "$(X dgraph)" -r "$ROOT" app
check dgraph '[ $LAST_RC -eq 0 ] && hasi "digraph" && has "liba>=1.0_1"' "xbps-dgraph app (grafo de metadados, formato dot)"
run dgraph-full "$(X dgraph)" -r "$ROOT" -f app
check dgraph-full '[ $LAST_RC -eq 0 ] && hasi "digraph" && has "liba" && has "libb"' "xbps-dgraph -f app (árvore completa de deps)"

# ---------------------------------------------------------------- remove
# os checks de remoção só valem se os arquivos existiam antes
HAD_APP=false; [ -e "$ROOT/usr/bin/app" ] && HAD_APP=true
HAD_LIBS=false; [ -e "$ROOT/usr/lib/liba.so.1" ] && [ -e "$ROOT/usr/lib/libb.so.1" ] && HAD_LIBS=true
run remove "$(X remove)" -r "$ROOT" -y app
check remove '$HAD_APP && [ $LAST_RC -eq 0 ] && [ ! -e "$ROOT/usr/bin/app" ]' "xbps-remove app apaga /usr/bin/app"
check remove-keeps-deps '[ -f "$ROOT/usr/lib/liba.so.1" ]' "remove sem -R mantém liba"
run remove-orphans "$(X remove)" -r "$ROOT" -y -o
check remove-orphans '$HAD_LIBS && [ $LAST_RC -eq 0 ] && [ ! -e "$ROOT/usr/lib/liba.so.1" ] && [ ! -L "$ROOT/usr/lib/liba.so" ] && [ ! -e "$ROOT/usr/lib/libb.so.1" ]' "xbps-remove -o remove órfãos liba+libb"
check remove-dirs '$HAD_LIBS && [ ! -d "$ROOT/usr/share/liba" ]' "diretórios vazios removidos"
run query-empty "$(X query)" -r "$ROOT" -l
check query-empty '$HAD_APP && [ $LAST_RC -eq 0 ] && ! has "ii "' "xbps-query -l vazio depois do remove"

# ---------------------------------------------------------------- uhelper
uh() { # uh <esperado-exit> <args...>
    local exp=$1; shift
    run "uhelper-$1" "$(X uhelper)" "$@"
    check "uhelper $*" "[ \$LAST_RC -eq $exp ]" "exit esperado $exp"
}
uh 255 cmpver 1.0_1 1.0_2
uh 1   cmpver 1.0_2 1.0_1
uh 0   cmpver 1.0_1 1.0_1
uh 1   cmpver 1.10_1 1.9_1
uh 255 cmpver 1.0rc1_1 1.0_1
uh 1   pkgmatch app-2.0_1 'app>=1.0'
uh 0   pkgmatch app-2.0_1 'app<1.0'
run uhelper-getpkgname "$(X uhelper)" getpkgname app-2.0_1
check "uhelper getpkgname" '[ "$(sed -n 2p "$LAST_LOG")" = app ]' "getpkgname app-2.0_1 = app"
run uhelper-getpkgversion "$(X uhelper)" getpkgversion app-2.0_1
check "uhelper getpkgversion" '[ "$(sed -n 2p "$LAST_LOG")" = 2.0_1 ]' "getpkgversion app-2.0_1 = 2.0_1"
run uhelper-getpkgrevision "$(X uhelper)" getpkgrevision app-2.0_1
check "uhelper getpkgrevision" '[ "$(sed -n 2p "$LAST_LOG")" = 1 ]' "getpkgrevision app-2.0_1 = 1"

# ---------------------------------------------------------------- resumo
echo
printf '%s\n' "${RESULTS[@]}"
echo
echo "TOTAL: $PASS passaram, $FAIL falharam  (logs em $LOG)"
[ "$FAIL" -eq 0 ]
