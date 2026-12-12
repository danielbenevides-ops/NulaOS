#!/bin/bash
# Reproduz o do_configure/do_build do template sunshine sem rede (rodar com: sudo unshare -n bash ...).
# Antes, com rede: clone com submódulos, baixe ffmpeg e boost pra $D e rode "npm ci" com npm_config_cache.
set -e
R=${1:?uso: compilar-sunshine-offline.sh <pasta-de-trabalho>}
S=$R/sunshine
D=$R/deps
export npm_config_cache=$R/npmcache npm_config_offline=true
export CC=gcc-14 CXX=g++-14
cmake -S "$S" -B "$R/build" -G Ninja -Wno-dev \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr \
  -DBUILD_DOCS=OFF -DBUILD_TESTS=OFF -DBUILD_WERROR=OFF \
  -DSUNSHINE_EXECUTABLE_PATH=/usr/bin/sunshine -DSUNSHINE_ASSETS_DIR=share/sunshine \
  -DSUNSHINE_ENABLE_CUDA=OFF -DCUDA_FAIL_ON_MISSING=OFF \
  -DSUNSHINE_ENABLE_TRAY=OFF \
  -DNPM_OFFLINE=ON -DFETCHCONTENT_FULLY_DISCONNECTED=ON \
  -DFETCHCONTENT_SOURCE_DIR_BOOST="$D/boost-1.89.0" \
  -DFFMPEG_PREPARED_BINARIES="$D/ffmpeg" \
  -DSUNSHINE_PUBLISHER_NAME=NulaOS
cmake --build "$R/build" -j4
DESTDIR="$R/destdir" cmake --install "$R/build"
