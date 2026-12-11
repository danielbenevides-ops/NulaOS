# Perfil de compilação NulaOS (camada 1). Use com:  source nula-env.sh
# Vale pra cargo (Rust) e pra C/C++ (gcc ou clang). x86-64-v3 = AVX2/FMA/BMI2 (Haswell+, Zen 1+).
# Reserva: NULA_NIVEL=x86-64-v2 pra máquinas sem AVX2.
: "${NULA_NIVEL:=x86-64-v3}"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=3
export CARGO_PROFILE_RELEASE_LTO=fat
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export CARGO_PROFILE_RELEASE_PANIC=abort
export CARGO_PROFILE_RELEASE_DEBUG=false
export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-C target-cpu=${NULA_NIVEL}"
export CFLAGS="-O2 -pipe -march=${NULA_NIVEL} -mtune=generic -flto=auto ${CFLAGS:-}"
export CXXFLAGS="$CFLAGS"
export LDFLAGS="-Wl,-O1,--as-needed -flto=auto ${LDFLAGS:-}"
