# e2fs-rs: lsattr, chattr, filefrag e e2label em Rust

`nula-e2fs` é um binário só (multicall) com quatro ferramentas pequenas do **e2fsprogs 1.47.2**
(a versão do Void), com a mesma saída byte a byte (stdout, stderr e código de saída). Ele escolhe
a ferramenta pelo nome com que é chamado (`lsattr`, `chattr`, `filefrag`, `e2label`) ou por
`nula-e2fs FERRAMENTA args...`.

O e2fsprogs está marcado como **alto risco** no INVENTARIO.md (mexe em sistema de arquivos).
Por isso aqui **não** entra nada que formata, conserta ou mexe na estrutura do disco (mkfs,
tune2fs, e2fsck, resize2fs, debugfs...). Só ferramentas pequenas: duas que leem (lsattr,
filefrag), uma que só lê o superbloco de uma imagem (e2label) e o chattr, que muda atributos de
arquivo pelo mesmo ioctl do C.

Licença: GPL-2.0-or-later e LGPL-2.1-or-later, como o e2fsprogs no template do Void (os programas
são GPL; os pedaços de lib/e2p e lib/ext2fs são LGPL), mais MIT (o jeito de escrever erro do
com_err, lib/et). O getopt é cópia do da glibc (LGPL-2.1-or-later), trazida do utillinux-rs.

| ferramenta | igual ao C? | tempo (C → Rust) | RAM (C → Rust) | ligada? |
|---|---|---|---|---|
| lsattr | 17290/17290 (+ 17290/17290 com outra semente) | 1,01 → 0,76 ms; -R ~700 entradas 2,80 → 2,42 ms | 2164 → 564 KB | sim |
| chattr | 16230/16230 (+ 16230/16230) | 1,14 → 0,79 ms; -R 600 arquivos 3,13 → 2,95 ms | 2024 → 568 KB | sim |
| filefrag | 40950/40950 (+ 40950/40950) | 0,94 → 0,77 ms; -v 400 extents 1,06 → 0,92 ms | 1772 → 568 KB | sim |
| e2label (só ler) | 1930/1930 (dentro e fora do namespace) | imagem em arquivo 1,49 → 0,89 ms; dispositivo/montado/defeito vai pro C: 1,44 → 2,21 ms | 2856 → 564 KB (igual ao C quando repassa) | **não** (fica no binário sem link) |

O e2label não foi ligado: no uso comum (`e2label /dev/sdXN`, ou fs montado) ele sempre passa
pro C e fica ~0,7 ms mais lento. Ele só ganha em imagem em arquivo; pra isso chame
`/usr/lib/nula/e2fs/bin/nula-e2fs e2label imagem.img`.

Números de tempo: `taskset -c 3 hyperfine -N`; RAM: ru_maxrss, mediana de 40 rodadas. Tudo em
`medicoes/medicoes.txt`. Binário: 852.704 bytes (estático; o C usa ~20 a 400 KB de bibliotecas
que o e2fsprogs já instala).

## Como ligar (opt-in)

O pacote instala em `/usr/lib/nula/e2fs/bin` e não troca nada do sistema. Pra usar:
`export NULA_E2FS=1` no `~/.profile` (o `/etc/profile.d/nula-e2fs.sh` põe a pasta no começo do
PATH), ou chamar direto `/usr/lib/nula/e2fs/bin/lsattr`. Links: lsattr, chattr, filefrag
(lista em `pacote/FERRAMENTAS`). Scripts do sistema continuam no C.

## O que vai pro C (mesmos argumentos, mesmo argv[0])

- `-V` em lsattr, chattr e filefrag (é o que imprime a versão; no chattr também liga o modo
  verboso). Qualquer argumento de opção que tenha um "V" já manda pro C: repassar a mais nunca
  muda a saída, só custa um exec.
- Locale com tradução instalada (do e2fsprogs ou da glibc): o C traduz as mensagens.
- e2label: tudo que não seja `e2label ARQUIVO` de uma imagem em arquivo comum, não montada, com
  superbloco válido. Trocar o nome (`e2label X novo`), dispositivo de bloco, `LABEL=`/`UUID=`,
  `?` no nome, imagem montada por loop, superbloco com defeito, journal device, variáveis
  `EXT2FS_PRETEND_*`/`SOURCE_DATE_EPOCH`: tudo vai pro C. Ou seja, o Rust nunca escreve no disco.
- O C é procurado em `/usr/bin` e depois `/usr/sbin` (ou na pasta de `NULA_E2FS_C`). Se só achar
  o próprio nula-e2fs, para com erro em vez de chamar a si mesmo.

## Diferenças conhecidas

- Nenhuma nos testes. O binário multicall precisa ser chamado com o nome da ferramenta: com
  `exec -a outro_nome` ele não sabe qual é (o C não liga pro nome, menos o tune2fs/e2label).
- Saída com `>/dev/full`, `2>/dev/full`, `>&-` e `2>&-`: igual ao C (esses programas do
  e2fsprogs não conferem erro de escrita; o código de saída não muda). Nada de panic: a saída
  passa por `comum.rs` (buffer igual ao do stdio, stderr sem buffer).

## Testes (tudo em arquivos próprios, nada da máquina)

As imagens são arquivos em `/tmp/e2-img` criados pelo mke2fs 1.47.2 compilado aqui
(`bash testes/cria_imagens.sh`) e montadas só dentro de um `unshare -m` (`testes/ns.sh`), junto
com um tmpfs e um ramfs (fs que não tem atributos). O `ns.sh` tira +i/+a de tudo e desmonta ao
sair. O chattr só mexe em `/tmp/e2-mnt/*/c`, apagada e criada de novo antes de cada execução.

```
bash testes/cria_imagens.sh                          # uma vez
bash testes/ns.sh python3 -I testes/lsattr_casos.py  # e chattr_, filefrag_, e2label_casos.py
NULA_SEMENTE=1 bash testes/ns.sh python3 -I testes/filefrag_casos.py
bash testes/ns.sh python3 -I testes/medir.py lsattr '-R /tmp/e2-mnt/ext4/t'
```
Variáveis: `NULA_C_DIR` (C de referência, padrão /tmp/e2-cbin), `NULA_RS` (o nula-e2fs),
`NULA_VERBOSO=1`, `NULA_REDIR=0` (não testa /dev/full e fd fechado).

No Void (como root), usando o e2fsprogs do sistema como referência:
```
export NULA_E2_MKE2FS=/usr/bin/mke2fs NULA_E2_CHATTR_C=/usr/bin/chattr
export NULA_C_DIR=/usr/bin NULA_RS=/usr/lib/nula/e2fs/bin/nula-e2fs
bash testes/cria_imagens.sh
bash testes/ns.sh python3 -I testes/lsattr_casos.py   # e os outros
```

## Compilar e empacotar

`bash build.sh` (perfil Nula + enxuto, opt 3, estático; alvo em /tmp/e2-target porque a pasta
compartilhada é noexec). Pacote: `bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE` gera
`pacotes/nula-e2fs-0.1.0_1.x86_64.xbps` e `pacotes/SHA256SUMS`. Template do xbps-src em
`pacote/srcpkgs/nula-e2fs/template` (do_build com o perfil enxuto).

Escolhas medidas (medicoes/medicoes.txt): estático gasta ~1 MB a menos de RAM que o dinâmico
(586 contra 1548 KB) e é até 12% mais rápido; opt "s" ficou 2-3% mais lento e só 30 KB menor,
então fica opt 3.

## Pastas

- `nula-e2fs/src/`: `main.rs` (escolhe a ferramenta), `comum.rs` (saída, com_err, perror,
  strtol/strtoul, iterate_on_dir, repasse pro C), `e2p.rs` (fgetflags/fsetflags/versão/projeto e
  print_flags da lib/e2p), `lsattr.rs`, `chattr.rs`, `filefrag.rs`, `e2label.rs`, `gnu_getopt.rs`.
- `testes/`: casos, `comum.py` (comparação), `fixtures.py` (arquivos de teste), `ns.sh`,
  `cria_imagens.sh`, `medir.py`, `maxrss.c`.
- `medicoes/`, `pacote/`, `pacotes/`, `PROGRESSO.md`.

## O que o Void deveria testar

1. Rodar os 4 `*_casos.py` com o e2fsprogs 1.47.2 do próprio Void como referência (aqui a
   referência foi compilada do fonte com os configure_args do template; o Void pode ter patches
   ou CFLAGS diferentes).
2. Locale pt_BR com as traduções do e2fsprogs instaladas: conferir que vai pro C (`NULA_E2FS_DEBUG=1`).
3. `lsattr`/`chattr` em btrfs, xfs e f2fs de verdade (aqui só ext2/ext4/tmpfs/ramfs/proc): flags
   como C (No_COW) e x (DAX) e `-p` (projeto: o kernel daqui não tem quota, então só testamos 0 e
   o erro).
4. `filefrag` em btrfs (extents compartilhados, "shared"), xfs e arquivos criptografados.
5. `e2label` num dispositivo de verdade e numa partição montada: tem que ir pro C.
