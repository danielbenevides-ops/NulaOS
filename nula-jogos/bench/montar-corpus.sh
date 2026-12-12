#!/bin/bash
# Compila os shaders GLSL em SPIR-V e monta duas listas:
#   treino.lst  (usado só pro PGO aprender): shaders do vkmark e os compute do próprio Mesa
#   medida.lst  (nunca visto no treino): pós-processamento do vkBasalt (SMAA, FXAA, CAS...) + shaders de jogo escritos à mão
# Uso: montar-corpus.sh DIR_MESA DIR_VKMARK DIR_VKBASALT DIR_SAIDA
set -u
MESA=$1 VKM=$2 VKB=$3 OUT=$4
AQUI=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$OUT/spv"; : > "$OUT/treino.lst"; : > "$OUT/medida.lst"
c() { # c ARQ ESTAGIO NOME [extras]
  glslangValidator -V --target-env vulkan1.2 -S "$2" -o "$OUT/spv/$3.spv" "$1" "${@:4}" >/dev/null 2>&1 && echo "$OUT/spv/$3.spv"; }
FSV=$(c "$AQUI/shaders/proprios/fullscreen.vert" vert fullscreen)
# treino: vkmark
for f in "$VKM"/data/shaders/*.frag; do b=$(basename "$f" .frag); v="$VKM/data/shaders/$b.vert"
  [ -f "$v" ] || v="$VKM/data/shaders/$(echo "$b" | sed 's/-[^-]*$//').vert"
  [ -f "$v" ] || v="$VKM/data/shaders/light-basic.vert"
  fs=$(c "$f" frag "vkm-$b-f") && vs=$(c "$v" vert "vkm-$b-v") && echo "gfx $vs $fs" >> "$OUT/treino.lst"; done
# treino: compute do Mesa (os que compilam sozinhos)
find "$MESA/src" -name '*.comp' | sort | while read -r f; do n=$(echo "$f" | sed "s|$MESA/||;s|/|_|g")
  s=$(c "$f" comp "mesa-$n" -I"$(dirname "$f")" -I"$MESA/src" --target-env vulkan1.2) && echo "comp $s" >> "$OUT/treino.lst"; done
# medida: vkBasalt
for f in "$VKB"/src/shader/*.frag.glsl; do b=$(basename "$f" .frag.glsl); v="$VKB/src/shader/$b.vert.glsl"
  [ -f "$v" ] || v="$VKB/src/shader/$(echo "$b" | sed 's/_[^_]*$//').vert.glsl"; [ -f "$v" ] || v=""
  fs=$(c "$f" frag "vkb-$b-f") || continue
  if [ -n "$v" ] && vs=$(c "$v" vert "vkb-$b-v"); then :; else vs=$(c "$VKB/src/shader/full_screen_triangle.vert.glsl" vert vkb-fst); fi
  echo "gfx $vs $fs" >> "$OUT/medida.lst"; done
# medida: shaders de jogo escritos à mão
P="$AQUI/shaders/proprios"
for f in "$P"/*.comp; do s=$(c "$f" comp "pr-$(basename "$f" .comp)") && echo "comp $s" >> "$OUT/medida.lst"; done
echo "gfx $(c "$P/pbr_forward.vert" vert pr-pbr-v) $(c "$P/pbr_forward.frag" frag pr-pbr-f)" >> "$OUT/medida.lst"
echo "gfx $(c "$P/skinned.vert" vert pr-skin-v) $(c "$P/gbuffer.frag" frag pr-gbuf-f)" >> "$OUT/medida.lst"
echo "gfx $FSV $(c "$P/ssao.frag" frag pr-ssao-f)" >> "$OUT/medida.lst"
wc -l "$OUT/treino.lst" "$OUT/medida.lst"
