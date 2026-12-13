# NulaOS: perfil C/C++ do xbps-src (camada 1 + PGO do "compilador Nula" pra pacotes em C).
# Este arquivo é lido pelo setup_pkg (common/xbps-src/shutils/common.sh), logo depois
# de o xbps-src escolher as ferramentas nativas (CC=cc etc.). Quem liga é o arquivo
# etc/nula-c.conf do void-packages (o aplicar.sh copia este arquivo e põe o gancho):
#
#   NULA_C=clang            # clang | gcc (gcc = só -march, pra separar o efeito do -march)
#   NULA_C_NIVEL=x86-64-v3  # x86-64-v3 | znver2 | x86-64-v2 ...
#   NULA_C_LTO=thin         # thin | full | no  (só no clang)
#   NULA_C_PGO=no           # no | gen (compila instrumentado) | use (usa o perfil)
#   NULA_C_PGO_ARQ=/host/nula-pgo/zstd-x86-64-v3.profdata   # com PGO=use (/host = hostdir)
#   NULA_C_PACOTES="zstd"   # só esses pacotes-fonte ganham o perfil; o resto fica padrão
#
# Sem o conf (ou com NULA_C vazio) nada muda: o pacote sai igual ao do Void.
# Cross e bootstrap ficam sempre no padrão.
if [ -r "${XBPS_DISTDIR}/etc/nula-c.conf" ]; then
	. "${XBPS_DISTDIR}/etc/nula-c.conf"
fi
if [ -n "$NULA_C" ] && [ -z "$cross" ] && [ -n "$CHROOT_READY" ] && [ -z "$nula_c_desligado" ] \
	&& [[ " ${NULA_C_PACOTES} " == *" ${sourcepkg} "* ]]; then
	: ${NULA_C_NIVEL:=x86-64-v3}
	_nula_march="-march=${NULA_C_NIVEL}"
	case "$NULA_C_NIVEL" in
		x86-64*) _nula_march+=" -mtune=generic";;
	esac
	if [ "$NULA_C" = clang ]; then
		hostmakedepends+=" clang lld llvm"
		export CC=clang CXX=clang++ CPP="clang -E" GCC=clang
		export AR=llvm-ar NM=llvm-nm RANLIB=llvm-ranlib
		_nula_f="-O3 ${_nula_march}"
		_nula_l="-fuse-ld=lld -O3 ${_nula_march}"
		case "${NULA_C_LTO:-thin}" in
			thin) _nula_f+=" -flto=thin -ffat-lto-objects"; _nula_l+=" -flto=thin -ffat-lto-objects";;
			full) _nula_f+=" -flto -ffat-lto-objects"; _nula_l+=" -flto -ffat-lto-objects";;
		esac
		case "${NULA_C_PGO:-no}" in
			gen) _nula_f+=" -fprofile-generate"; _nula_l+=" -fprofile-generate";;
			use)
				_nula_f+=" -fprofile-use=${NULA_C_PGO_ARQ} -Wno-profile-instr-unprofiled -Wno-profile-instr-out-of-date -Wno-backend-plugin"
				_nula_l+=" -fprofile-use=${NULA_C_PGO_ARQ}";;
		esac
	else
		_nula_f="${_nula_march}"
		_nula_l=""
	fi
	export CFLAGS="$CFLAGS ${_nula_f}"
	export CXXFLAGS="$CXXFLAGS ${_nula_f}"
	export LDFLAGS="$LDFLAGS ${_nula_l}"
	export NULA_C_ATIVO="${NULA_C} ${NULA_C_NIVEL} lto=${NULA_C_LTO:-thin} pgo=${NULA_C_PGO:-no}"
	unset _nula_f _nula_l _nula_march
fi
