# PROGRESSO do e2fs-rs (atualizado a cada ferramenta)

Referência: e2fsprogs **1.47.2** (a versão do Void), clonado do repositório oficial
(github.com/tytso/e2fsprogs, tag v1.47.2, commit c3cce4a0) em /tmp/e2-src e compilado com os
mesmos `configure_args` do template do Void (CFLAGS -O2 -pipe -mtune=generic, bibliotecas
compartilhadas, rpath pra /tmp/e2-c/usr/lib) em /tmp/e2-c. O kernel.org está bloqueado aqui.
Links dos binários em C em /tmp/e2-cbin.

Imagens de teste: arquivos em /tmp/e2-img (ext4 4k com inline_data/verity, ext2 1k, ext4 1k)
criados com o mke2fs 1.47.2 (`bash testes/cria_imagens.sh`), montadas só dentro de um
`unshare -m` (`bash testes/ns.sh COMANDO`), mais um tmpfs e um ramfs (fs sem atributos).
O ns.sh tira +i/+a de tudo e desmonta ao sair.

Compilar: `bash build.sh` (perfil Nula + enxuto, opt 3, estático). Binário em
/tmp/e2-target/x86_64-unknown-linux-gnu/release/nula-e2fs, links em /tmp/e2-bin.

## 1. lsattr — PRONTA
- Testes: `bash testes/ns.sh python3 -I testes/lsattr_casos.py` → **17290/17290 iguais**
  (1729 casos × C e C.UTF-8 × normal, >/dev/full, 2>/dev/full, >&-, 2>&-). Inclui -R -a -d -l
  -p -v, links (arquivo, pasta, quebrado, ciclo), fifo, socket, dispositivo, nomes com espaço,
  acento, quebra de linha e 255 bytes, pasta com 600 arquivos (htree), 40 níveis, ext2/ext4/
  ext4 1k/tmpfs/ramfs (ramfs não suporta: "Operation not supported"), /proc, usuário nobody
  (sem permissão), erros de opção, POSIXLY_CORRECT e argv[0] diferente.
- -V vai pro C (é a única coisa que imprime a versão).
- Tempo (taskset -c 3, hyperfine) e RAM (ru_maxrss, 40 rodadas, menor/mediana/maior):

| caso | C | Rust | RSS C | RSS Rust |
|---|---|---|---|---|
| 1 arquivo | 1,04 ms | 0,75 ms (1,39x) | 2164 KB | 586 KB |
| pasta (46 entradas) | 1,07 ms | 0,84 ms (1,28x) | 2156 KB | 600 KB |
| -R pasta (~700 entradas) | 2,68 ms | 2,44 ms (1,10x) | 2412 KB | 836 KB |
| -Ralvp pasta | 4,43 ms | 3,97 ms (1,11x) | 2412 KB | 852 KB |
- **Ligada** (mais rápida e ~1,5 MB a menos de RAM).

## 2. chattr — PRONTA
- Só mexe em arquivos de teste: `/tmp/e2-mnt/{ext4,ext2,tmpfs,ramfs}/c`, árvore apagada e criada
  de novo (igual) antes de cada execução do C e do Rust; depois de cada uma compara stdout,
  stderr, código de saída **e o estado** de todos os arquivos (atributos, se a versão mudou e
  pra quanto, projeto).
- Testes: `bash testes/ns.sh python3 -I testes/chattr_casos.py` → 16218/16230 na 1ª rodada; as
  12 diferenças eram de um caso de teste errado (argv[0] = "x": o binário multicall não sabe que
  ferramenta é; trocado por "/x/y/chattr"). Inclui +i -i +a -a +A +d +S +D +T +j +s +u +c +m +e
  -e +C +x +F +P +t, =, -R, -f, -v (decimal, hexa, octal, negativo, estouro, vazio), -p, erros
  (+Z, -Z, +V, "=a +i", "+i -i", -v sem número, "-v 08", "-v 0x"...), links, fifo, socket,
  dispositivo, pasta imutável, sem permissão (nobody), ramfs (não suporta).
- -V (verboso + versão) vai pro C.
- Tempo e RAM:

| caso | C | Rust | RSS C | RSS Rust |
|---|---|---|---|---|
| +d 1 arquivo | 0,97 ms | 0,76 ms (1,28x) | 2028 KB | 580 KB |
| -R +d pasta com 600 | 3,16 ms | 2,94 ms (1,07x) | 2154 KB | 596 KB |
| -Rf =d 40 níveis | 1,40 ms | 1,13 ms (1,24x) | 2284 KB | 836 KB |
- **Ligada**.

## 3. filefrag — PRONTA
- Testes: `bash testes/ns.sh python3 -I testes/filefrag_casos.py` → **40950/40950 iguais**
  (4095 casos × 2 locales × 5 saídas). Opções -v -e -E -x -s -k -b (512, 4096, 1k, 2K, 1M, 1g,
  0, 3, 4095, sem número, 2G/-1/estouro = erro "over 1GB", -b sem valor colado), -B (FIBMAP,
  inclusive ext2 com blocos indiretos: "Discontinuity" e "perfection would be"), -X (hexa), -P,
  vários arquivos de uma vez (larguras que crescem, "Filesystem type" só quando muda o fs),
  arquivos esparsos com 400 extents (mais de uma chamada FIEMAP), fragmentados, fallocate
  (unwritten), inline, xattr, buraco no fim, pastas, links, ramfs/tmpfs/proc (sem FIEMAP/FIBMAP),
  nobody ("FIBMAP requires root privileges", sem permissão).
- -V vai pro C.

| caso | C | Rust | RSS C | RSS Rust |
|---|---|---|---|---|
| 1 arquivo | 0,93 ms | 0,78 ms (1,19x) | 1772 KB | 580 KB |
| -v 400 extents | 1,12 ms | 1,00 ms (1,12x) | 1772 KB | 520 KB |
| 4 arquivos | 1,01 ms | 0,85 ms (1,18x) | 1772 KB | 584 KB |
| -B 10 MB esparso (10240 FIBMAP) | 1,34 ms | 1,20 ms (1,11x) | 1772 KB | 520 KB |
- **Ligada**.

## 4. e2label (só leitura) — PRONTA
- Só `e2label ARQUIVO` de imagem em arquivo comum, não montada: as mesmas checagens do
  ext2fs_open2 (SUPER_ONLY: crc32c do superbloco, magic, revisão, recursos, tamanhos, contas
  dos grupos) e imprime o nome do volume. Todo o resto vai pro C sem mudar nada: 2 argumentos
  (trocar o nome = escrita), dispositivo de bloco, LABEL=/UUID=, "?", imagem montada (loop ou
  mesmo arquivo) ou em swap, superbloco com qualquer problema, journal device, variáveis
  EXT2FS_PRETEND_* etc.
- Testes: `bash testes/ns.sh python3 -I testes/e2label_casos.py` → **1930/1930 iguais** (dentro
  do namespace, com as imagens grandes montadas) e 1930/1930 fora dele (não montadas). 193
  arquivos: 11 imagens criadas com o mke2fs 1.47.2 (ext2/3/4, 64bit+meta_bg, bigalloc, journal
  device, sem metadata_csum, mmp, inode 128), 20 nomes de volume (vazio, 16 bytes, acento, bytes
  inválidos, tab, quebra de linha), 24 superblocos com defeito de propósito, 120 com um byte
  sorteado trocado, arquivo curto/vazio/texto, pasta, /dev/null, LABEL=, UUID=, "?". O Rust
  respondeu 68 de 182 imagens; as outras (com defeito) foram pro C.
- Tempo/RAM: imagem boa 1,41 → 0,89 ms (1,59x), RSS 2848 → 568 KB. Imagem com defeito (vai pro
  C): 1,96 → 2,59 ms (um exec a mais), mesma RAM.
- ~~Ligada~~ → **sem link** (decidido no fim): no uso comum (dispositivo de bloco ou fs montado)
  sempre passa pro C e fica 0,7 ms mais lento (1,44 → 2,21 ms com a imagem montada). Fica no
  binário: `nula-e2fs e2label imagem.img`.

## dumpe2fs -h — NÃO FEITO
Fica pra outra leva: imprime ~70 campos do superbloco (lib/e2p/ls.c), a lista de recursos e o
superbloco do journal, e abre o fs inteiro (descritores de grupo com checksum). Não deu tempo de
fazer com a mesma garantia das outras.

## Fim (13/12)
- Rodada final com o binário do pacote (sha256 6820237a...): lsattr 17290/17290, chattr
  16230/16230, filefrag 40950/40950, e2label 1930/1930; de novo com NULA_SEMENTE=1: lsattr
  17290/17290, filefrag 40950/40950, chattr 16230/16230. Total: 151.160 comparações, todas iguais.
- Medições finais em medicoes/medicoes.txt. Estático opt 3 escolhido (dinâmico: +1 MB de RAM;
  opt s: 1-3% mais lento).
- Pacote: pacotes/nula-e2fs-0.1.0_1.x86_64.xbps (links: lsattr, chattr, filefrag).
- No fim o ns.sh tirou +i/+a de tudo e desmontou; conferido que não sobrou montagem nem loop.

## Linha sugerida pro INVENTARIO.md (não mexi nele)
| e2fsprogs | 1.47.2 | 1504 | opt-in (lsattr, chattr, filefrag) | **nula-e2fs 0.1.0** (nosso, `e2fs-rs/`) | sim nas 3 ligadas; -V e tradução passam pro C | iguais ao C 1.47.2 compilado como no Void (151 mil comparações); 1,06x a 1,43x mais rápidos e −1,2 a −1,9 MB de RAM; e2label só leitura no binário sem link; mkfs/tune2fs/e2fsck/resize2fs/debugfs/dumpe2fs ficam em C (alto risco) |
