#!/bin/bash
# Roda no container void-glibc-full (root, --privileged) do workflow nula-perfil-c.
# Uso: rodar-pacote.sh <pacote> [repetições]
# Compila o pacote com o template do Void (padrão) e com o perfil C Nula em várias
# variantes, treina o PGO, roda os testes do template e mede (bench.py).
set -uo pipefail
PKG=${1:?pacote}; REPS=${2:-5}
# "bash@base": em vez da bateria inteira, mede o PGO sem -march (x86-64 genérico, o que
# poderia ir na ISO) contra o padrão e o clang-v3-pgo
EXTRA=; case "$PKG" in *@*) EXTRA=${PKG#*@}; PKG=${PKG%@*};; esac
CI=$(cd "$(dirname "$0")" && pwd); PC=$(dirname "$CI")
W=/tmp/nula-c; S=$W/saida/$PKG${EXTRA:+-$EXTRA}; VP=$W/vp
mkdir -p "$S/logs" "$S/xbps" "$W/raiz"
exec > >(tee -a "$S/logs/rodar.log") 2>&1
g() { echo "::group::$*"; }; ge() { echo "::endgroup::"; }
JSON="$S/build.jsonl"; : > "$JSON"
reg() { echo "$1" >> "$JSON"; }

case "$PKG" in
	zstd|xz|bash|openssl) MODO=bench;;
	*) MODO=build;;
esac

g "CPU"
grep -m1 'model name' /proc/cpuinfo | tee "$S/cpu.txt"; nproc | tee -a "$S/cpu.txt"
FLAGS=" $(grep -m1 '^flags' /proc/cpuinfo | cut -d: -f2) "
tem() { local f; for f in "$@"; do [[ "$FLAGS" == *" $f "* ]] || { echo "falta $f"; return 1; }; done; }
V3_OK=0; tem avx2 bmi1 bmi2 fma f16c movbe abm xsave && V3_OK=1
ZEN2_OK=0; tem avx2 bmi1 bmi2 fma f16c movbe abm sse4a adx popcnt clzero && ZEN2_OK=1
echo "x86-64-v3 roda aqui: $V3_OK | znver2 roda aqui: $ZEN2_OK" | tee -a "$S/cpu.txt"
ge

g "void-packages"
git clone -q --depth 1 https://github.com/void-linux/void-packages.git "$VP" || exit 1
git -C "$VP" log -1 --format='void-packages %H %cs' | tee "$S/void-packages.txt"
bash "$PC/aplicar.sh" "$VP" || exit 1
getent group xbuilder >/dev/null || groupadd xbuilder
id builder >/dev/null 2>&1 || useradd -G xbuilder -M builder
cat >> "$VP/etc/conf" <<X
XBPS_ALLOW_RESTRICTED=yes
XBPS_CHROOT_CMD=uchroot
X
mkdir -p "$VP/hostdir/nula-pgo"
chown -R builder:builder "$VP"
cd "$VP"
X() { sudo -Eu builder ./xbps-src "$@"; }
X binary-bootstrap > "$S/logs/bootstrap.log" 2>&1 || { tail -50 "$S/logs/bootstrap.log"; exit 1; }
grep "^version=" "srcpkgs/$PKG/template" | tee -a "$S/void-packages.txt"
ge

# variante <nome> <testar 0/1> <conf...>
variante() {
	local nome=$1 testar=$2; shift 2
	g "build $PKG $nome"
	printf '%s\n' "$@" "NULA_C_PACOTES=\"$PKG\"" > etc/nula-c.conf
	chown builder: etc/nula-c.conf
	rm -rf hostdir/binpkgs
	X clean "$PKG" >/dev/null 2>&1; X remove-autodeps >/dev/null 2>&1
	local t0=$(date +%s) rc trc=-1 tt=0
	X -j"$(nproc)" -f -C pkg "$PKG" > "$S/logs/$nome.log" 2>&1; rc=$?
	local tb=$(( $(date +%s) - t0 ))
	if [ $rc -ne 0 ]; then
		tail -40 "$S/logs/$nome.log"
	elif [ "$testar" = 1 ]; then
		t0=$(date +%s)
		X -j"$(nproc)" -Q check "$PKG" > "$S/logs/$nome-check.log" 2>&1; trc=$?
		tt=$(( $(date +%s) - t0 ))
		[ $trc -ne 0 ] && tail -40 "$S/logs/$nome-check.log"
	fi
	X clean "$PKG" >/dev/null 2>&1; X remove-autodeps >/dev/null 2>&1
	local tam=0
	mkdir -p "$S/xbps/$nome"; rm -rf "$W/raiz/$nome"; mkdir -p "$W/raiz/$nome"
	if [ $rc -eq 0 ]; then
		find hostdir/binpkgs -name '*.xbps' -exec cp {} "$S/xbps/$nome/" \;
		for f in "$S/xbps/$nome"/*.xbps; do
			case "$f" in *-dbg-*) continue;; esac
			tar -xf "$f" -C "$W/raiz/$nome" 2>/dev/null || tar --zstd -xf "$f" -C "$W/raiz/$nome"
		done
		# só o que roda: executáveis e .so (sem .a, headers e docs)
		tam=$(find "$W/raiz/$nome/usr/bin" "$W/raiz/$nome/usr/lib" "$W/raiz/$nome/usr/libexec" -type f \( -perm -u+x -o -name '*.so*' \) ! -name '*.a' -printf '%s\n' 2>/dev/null | awk '{s+=$1} END {print s+0}')
	fi
	reg "{\"pacote\":\"$PKG\",\"variante\":\"$nome\",\"build_rc\":$rc,\"build_s\":$tb,\"check_rc\":$trc,\"check_s\":$tt,\"tamanho_usr\":$tam}"
	echo "$nome: build rc=$rc (${tb}s) check rc=$trc (${tt}s) tamanho=$tam"
	ge
	return $rc
}

treinar() { # treinar <variante-gen> <clang|gcc> <destino: .profdata ou pasta de .gcda>
	local v=$1 tipo=$2 out=$3 d=$W/prof/$1
	g "treino PGO $v"
	rm -rf "$d" /tmp/nula-gcda; mkdir -p "$d"
	LLVM_PROFILE_FILE="$d/%m.profraw" bash -x "$CI/treino.sh" "$PKG" "$W/raiz/$v" "$W/treino" > "$S/logs/treino-$v.log" 2>&1
	echo "treino rc=$?"; tail -8 "$S/logs/treino-$v.log"
	if [ "$tipo" = gcc ]; then
		rm -rf "$out"; mkdir -p "$out"; cp -r /tmp/nula-gcda/. "$out/" 2>/dev/null
		echo "perfis gcda: $(find "$out" -name '*.gcda' | wc -l)"; find "$out" -name '*.gcda' | head -3
		chown -R builder: "$out"
		[ "$(find "$out" -name '*.gcda' | wc -l)" -gt 0 ]
	else
		echo "perfis: $(ls "$d" | wc -l)"
		local pd; pd=$(command -v llvm-profdata || ls /usr/lib/llvm/*/bin/llvm-profdata 2>/dev/null | sort -V | tail -1)
		"$pd" merge -o "$out" "$d"/*.profraw && chown builder: "$out" && "$pd" show "$out" | tail -4
	fi
	local rc=$?; ge; return $rc
}

BASE=('NULA_C=')
if [ "$MODO" = bench ] && [ "$EXTRA" = base ]; then
	variante padrao 0 "${BASE[@]}"
	if variante gcc-base-gen 0 NULA_C=gcc NULA_C_NIVEL=x86-64 NULA_C_LTO=auto NULA_C_PGO=gen \
		&& treinar gcc-base-gen gcc "hostdir/nula-pgo/gcc-$PKG-base"; then
		variante gcc-base-pgo 1 NULA_C=gcc NULA_C_NIVEL=x86-64 NULA_C_LTO=auto NULA_C_PGO=use NULA_C_PGO_ARQ=/host/nula-pgo/gcc-$PKG-base
	fi
	if variante clang-base-gen 0 NULA_C=clang NULA_C_NIVEL=x86-64 NULA_C_LTO=thin NULA_C_PGO=gen \
		&& treinar clang-base-gen clang "hostdir/nula-pgo/$PKG-base.profdata"; then
		variante clang-base-pgo 1 NULA_C=clang NULA_C_NIVEL=x86-64 NULA_C_LTO=thin NULA_C_PGO=use NULA_C_PGO_ARQ=/host/nula-pgo/$PKG-base.profdata
	fi
	if variante clang-v3-gen 0 NULA_C=clang NULA_C_NIVEL=x86-64-v3 NULA_C_LTO=thin NULA_C_PGO=gen && [ $V3_OK = 1 ] \
		&& treinar clang-v3-gen clang "hostdir/nula-pgo/$PKG-v3.profdata"; then
		variante clang-v3-pgo 0 NULA_C=clang NULA_C_NIVEL=x86-64-v3 NULA_C_LTO=thin NULA_C_PGO=use NULA_C_PGO_ARQ=/host/nula-pgo/$PKG-v3.profdata
	fi
	rm -rf "$S/xbps"/*-gen "$W/raiz"/*-gen
	g "bench"
	python3 -I "$CI/bench.py" "$PKG" "$W/raiz" "$S" "$REPS" "$W/dados" || echo "bench falhou rc=$?"
	ge
elif [ "$MODO" = bench ]; then
	variante padrao 1 "${BASE[@]}"
	variante gcc-v3 0 NULA_C=gcc NULA_C_NIVEL=x86-64-v3
	if variante gcc-v3-gen 0 NULA_C=gcc NULA_C_NIVEL=x86-64-v3 NULA_C_LTO=auto NULA_C_PGO=gen && [ $V3_OK = 1 ] \
		&& treinar gcc-v3-gen gcc "hostdir/nula-pgo/gcc-$PKG-v3"; then
		variante gcc-v3-pgo 1 NULA_C=gcc NULA_C_NIVEL=x86-64-v3 NULA_C_LTO=auto NULA_C_PGO=use NULA_C_PGO_ARQ=/host/nula-pgo/gcc-$PKG-v3
	fi
	variante clang-v3 0 NULA_C=clang NULA_C_NIVEL=x86-64-v3 NULA_C_LTO=thin
	if variante clang-v3-gen 0 NULA_C=clang NULA_C_NIVEL=x86-64-v3 NULA_C_LTO=thin NULA_C_PGO=gen && [ $V3_OK = 1 ] \
		&& treinar clang-v3-gen clang "hostdir/nula-pgo/$PKG-v3.profdata"; then
		variante clang-v3-pgo 1 NULA_C=clang NULA_C_NIVEL=x86-64-v3 NULA_C_LTO=thin NULA_C_PGO=use NULA_C_PGO_ARQ=/host/nula-pgo/$PKG-v3.profdata
	fi
	if [ $ZEN2_OK = 1 ]; then
		if variante clang-znver2-gen 0 NULA_C=clang NULA_C_NIVEL=znver2 NULA_C_LTO=thin NULA_C_PGO=gen \
			&& treinar clang-znver2-gen clang "hostdir/nula-pgo/$PKG-znver2.profdata"; then
			variante clang-znver2-pgo 1 NULA_C=clang NULA_C_NIVEL=znver2 NULA_C_LTO=thin NULA_C_PGO=use NULA_C_PGO_ARQ=/host/nula-pgo/$PKG-znver2.profdata
		fi
	else
		variante clang-znver2 0 NULA_C=clang NULA_C_NIVEL=znver2 NULA_C_LTO=thin
	fi
	rm -rf "$S/xbps"/*-gen "$W/raiz"/*-gen
	g "bench"
	python3 -I "$CI/bench.py" "$PKG" "$W/raiz" "$S" "$REPS" "$W/dados" || echo "bench falhou rc=$?"
	ge
else
	variante padrao 1 "${BASE[@]}"
	variante clang-v3 1 NULA_C=clang NULA_C_NIVEL=x86-64-v3 NULA_C_LTO=thin
fi
du -sh "$S/xbps"/* 2>/dev/null
# os artefatos não descem pra fora do GitHub; o resumo vai pro log do job
echo "=== RESUMO-BUILD ==="; cat "$JSON"
[ -f "$S/bench.json" ] && { echo "=== RESUMO-BENCH ==="; python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(json.dumps(d,ensure_ascii=False))' "$S/bench.json"; }
exit 0
