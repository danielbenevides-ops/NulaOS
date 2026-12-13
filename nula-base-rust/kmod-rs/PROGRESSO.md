# Progresso do kmod-rs (retomável)

Binário multicall `nula-kmod` (target em /tmp/km-target). Compilar:
`source ../perfil/nula-env.sh && CARGO_TARGET_DIR=/tmp/km-target cargo build --release`

## Pronto
- **modinfo**: `python3 -I testes/modinfo.py 400` → 5308/5308 iguais (C e C.UTF-8).
  Corrigido: signer com NUL no meio (o C imprime como string C).
- **lsmod**: `python3 -I testes/lsmod.py 1000` → 2012/2012 iguais (cenários falsos com unshare -m + bind
  em /proc e /sys). Corrigido: coresize inválido vira 0 (read_str_long zera antes de falhar).

- **depmod**: src/depmod.rs escrito (port completo do tools/depmod.c). Primeira checagem: árvore
  inteira do Ubuntu (6470 módulos) com -n e com -o: os 10 arquivos idênticos ao C (e aos do pacote
  Ubuntu). -vv ou mais repassa pro C (o C imprime ponteiros). `python3 -I testes/depmod.py 300` → 654/654 iguais (327 casos x 2 locales; compara stdout,
  stderr, código de saída e os 10 arquivos gerados byte a byte, com permissões).

- **modprobe**: src/modprobe.rs (-c, -D, -n, -R, --show-modversions/--show-exports, -r -n; carregar/remover
  de verdade, -s e -vv repassam pro C). `python3 -I testes/modprobe.py 1500` → 2918/2918 iguais
  (172 execuções fora da conta: o kmod C morre com SIGSEGV — índice estragado ou softdep circular no -r;
  o Rust também morre nesses casos de softdep circular, com estouro de pilha).
  Corrigido: texto do softdep no -c copia do 1º ao último pre: de uma vez (como o buffer do C).

- **medições** (medicoes/medicoes.txt, testes/medir.py): as 4 ferramentas mais rápidas (1,04x a 2,9x) e com
  menos pico de RAM que o C 31. depmod: 1449 → 1170 ms, 105 → 68 MB (guarda só alias/softdep do modinfo e
  zstd direto no tamanho final). Depois dessas mudanças: depmod.py 80 → 214/214, modinfo.py 150 → 4066/4066.
- pacote/: template, fazer_xbps.sh e files/nula-kmod.sh escritos (links decididos: os 4).

## A fazer
- README.md; gerar o .xbps; rodar de novo todos os testes no binário final.
- EXTRA (Void usa kmod 34.2): fonte do kmod 34.2 baixada do arquivo do Ubuntu em /tmp/km-k34/src/kmod-34.2
  (kmod_34.2.orig.tar.xz). Diferenças grandes 31→34: índice .bin em pré-ordem, weakdep (modules.weakdep),
  mensagens sempre com prioridade, --help/--version novos, opções velhas do depmod removidas, lsmod com
  getopt, .alias não é mais lido do modprobe.d. Void: -Dopenssl=disabled, zlib/xz/zstd ligados.
  Plano: compilar o 34.2 com meson em /tmp/km-k34/inst e portar as diferenças com feature "kmod34".

## Sessão 3 (continuação)
- template com os 4 links; binário Void (`--no-default-features --features gzip`) compila, .ko.gz testado.
- pacotes/nula-kmod-0.1.0_1.x86_64.xbps gerado (versão sem kmod34 ainda); README.md escrito; testes/preparar.sh.
- kmod 34.2 compilado como no Void (meson, -Dopenssl=disabled, zstd/xz/zlib) em /tmp/km-k34/build/kmod.
  Contra ele (KMOD_C=/tmp/km-k34/build/kmod): lsmod 54/312, modinfo 3054/3538, modprobe 170/390.
  testes/comum.py: KM_DIFS=arquivo grava um resumo de cada diferença (pra agrupar).
- Em andamento: feature `kmod34` (+ `sem-openssl`) pra bater com o 34.2 do Void.
- feature kmod34 (+sem-openssl), binário de teste com NULA_KMOD_C=/tmp/km-k34/build/kmod (passthrough vai pro 34.2):
  `NULA_KMOD_C=/tmp/km-k34/build/kmod CARGO_TARGET_DIR=/tmp/km-target34t cargo build --release --no-default-features --features kmod34,sem-openssl`
  Contra o C 34.2: lsmod 338/338, modinfo 3778/3778 (com .ko.gz), modprobe 686/686 (weakdep, .alias ignorado).
  Feito: log "libkmod: PRIO: fn:", lsmod novo, assinatura sem OpenSSL, carga zstd/xz/gzip do 34 (gzip via libz),
  weakdep no modprobe.d e no -c, help do --wait. Falta: depmod 34.

## Sessão 4
- main.rs com #![no_main] + libgcc_eh estático (menos RSS, sem mexer em SIGPIPE, igual ao C).
- dl.rs: na versão kmod34 libzstd/liblzma/libz abertas por dlopen só quando aparece módulo comprimido
  (como o kmod 34 com -Ddlopen); zstd-safe/xz2 viraram opcionais (feature libs-ligadas, só no build 31).
  Binário do Void agora só depende da libc.
- Falta: rodar testes de novo, medir contra o 34.2, decidir links, gerar .xbps, README/medicoes.
- Medição (RUNS=20) depois do dlopen: lsmod e modinfo empatados ou melhores, mas modprobe -c 4,5 vs 6,7 ms
  (o C 34 ficou mais rápido) e modinfo-F-alias-200 +200 KB de RAM. Causa da RAM: o binário inteiro
  (550 KB de .text com opt-level 3) fica residente (fault-around do kernel mapeia 64 KB em volta de
  cada página tocada); o kmod C tem 110 KB de .text.
- Feito: lsmod guarda só os nomes (sem kmod_module), stdout com buffer fixo de 16 KB, dump dos índices
  sem alocação por nó/linha, u32at/chars/cstr com memchr e inline, Elf::uint direto (le/be).
  modprobe -c agora 3,9 ms vs 4,8 do C.
- Teste: opt-level "s" só no crate nula-kmod (Cargo.toml, [profile.release.package.nula-kmod]) baixa
  o .text pra 460 KB. Medindo s x 3 com RUNS=100 pra decidir.
- Box nos Module do Ctx (slot morto custa 8 bytes), getopt sem copiar os argumentos, Elf com inline.
- opt-level "s" só no crate (Cargo.toml) — decidido: mesmo tempo, menos RAM que opt 3.
- Testes no binário final (sessão 4): contra 34.2 lsmod 838/838, modinfo 4606/4606, depmod 536/536,
  modprobe 2086/2086 (4 execuções fora: C morreu); contra 31 lsmod 638/638, modinfo 4114/4114,
  depmod 368/368, modprobe 1218/1218 (72 fora: C morreu).
- Binário final (strip): /tmp/km-final/nula-kmod, 576384 bytes, só libc.
- Falta: medição limpa final (rodando), decidir links, .xbps, README, medicoes.
- Mais RAM: argv usado direto (sem copiar), load_xz inline(never) (16 KB de pilha só pra xz).
  modinfo -F alias com 200 arquivos agora empata com o C (7196 x 7220 KB).
- Binário final: /tmp/km-final/nula-kmod (576088 bytes). Rodando testes + medição final (tudo.sh).
- README.md reescrito (faltam os números: marcadores __IGUAIS34__ etc.).

## Estado final (sessão 4)
- Testes no binário final: contra 34.2 lsmod 838/838, modinfo 4606/4606, depmod 536/536, modprobe
  2086/2086 (4 fora: C morreu); contra 31 lsmod 638/638, modinfo 4114/4114, depmod 368/368,
  modprobe 1218/1218 (72 fora: C morreu).
- Medições finais em medicoes/medicoes.txt (34.2 e 31). As 4 ferramentas ganham link; modinfo empata
  com o 34.2 (dentro do desvio), o resto ganha em tempo e RAM.
- pacotes/nula-kmod-0.1.0_1.x86_64.xbps, sha256 a8f86fb29c04ecea35de312bb02f59544767aa9550e95885aedddacf8b2f73f9
  (binário 576088 bytes, sha256 4b09821a...072c, só libc; depende de kmod>=34_1, libzstd, liblzma, zlib).
- README.md atualizado. Não feito: tracepath (item 5).

## 13/12: perfil enxuto, revisão 0.1.0_2

- Perfil enxuto testado (std recompilada, panic=immediate-abort). Crate em "s" (Cargo.toml), std em s ou 3.
- 1ª medição: modprobe -c mais lento com enx 3; callgrind: extend_from_slice e o closure "linha" do
  dump_at não eram mais embutidos (+11% instruções). Conserto: junta() e linha() #[inline(always)]
  no index.rs e reserve só quando falta espaço. Depois: enx 3 21,98 M contra 22,31 M da atual.
- Adotado enx 3: 269 KB (era 577), RAM -100 a -250 KB, tempo igual (rodadas alternadas).
- Testes: lsmod 838/838, modinfo 4606/4606, depmod 536/536, modprobe 2086/2086 (contra o 34.2).
- >/dev/full, 2>/dev/full, >&-, 2>&-: igual ao C.
- Template (do_build enxuto, revision=2, hostmakedepends rust-src), fazer_xbps.sh 0.1.0_2, .xbps novo.
