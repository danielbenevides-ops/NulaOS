# iputils-rs: tracepath, arping e clockdiff em Rust

Um binário só, `nula-iputils`, que faz o papel do tracepath, do arping e do clockdiff do
**iputils 20250605** (a versão do Void). Ele escolhe a ferramenta pelo nome com que é chamado (link
simbólico) ou pelo primeiro argumento (`nula-iputils tracepath -n 127.0.0.1`). O ping já existe à
parte: é o nula-ping (base-rs), que entra por alternatives.

A saída é a mesma do C byte a byte: stdout, stderr e código de saída, em LC_ALL=C e C.UTF-8, também
com `>/dev/full`, `2>/dev/full`, `>&-` e `2>&-`. O `-V` também é igual ("X from iputils 20250605").
Onde há tempo de ida e volta, os testes trocam só os números de tempo (e, no clockdiff, só a hora em
segundos da primeira coluna).

## Ferramentas

| ferramenta | licença | iguais ao C | tempo C → Rust | pico de RAM C → Rust | ligada |
|---|---|---|---|---|---|
| tracepath | GPL-2.0-or-later | 1040/1040 | empate (0,99–1,00x em lotes alternados; ≈0,9–1,1 ms) | igual (2048 → 2048, 2236 → 2236, 2364 → 2364 KB) | sim |
| arping | GPL-2.0-or-later | 878/878 | igual (≈16 ms de espera do próprio arping); -V 0,92 → 0,88 ms | 2292 → 2196 KB (sem libcap) | sim |
| clockdiff | BSD-3-Clause | 506/506 + 3/3 no modo interativo | -V 1,00 → 0,95 ms; 127.0.0.1 1,25 → 1,14 ms | 2348 → 2316 KB | sim |

Números completos em `medicoes/medicoes.txt`; resumo dos testes em `medicoes/testes.txt`.

Binário: 42.320 bytes, ligado dinâmico na glibc (a saída passa pelo stdio dela, como no C; usa
__isoc23_strtol, então glibc >= 2.38). Os C do Void somam 68 KB (18,6 + 26,8 + 22,7 KB) e o arping e
o clockdiff ainda puxam a libcap.

## Como foi feito
- `#![no_main]` com o `main` do C: a std não reabre os fds 0/1/2 nem mexe no SIGPIPE. Toda a saída
  vai pelo stdio da glibc (`src/c.rs`: __printf_chk, __fprintf_chk, error(), dcgettext, getopt,
  close_stdout portado), então buffer, mensagens de erro de escrita e traduções saem iguais.
  Sem mensagem de panic: não há unwrap/expect, e com panic=immediate-abort uma checagem de
  índice que falhasse viraria abort seco (nos testes nunca aconteceu).
- Capacidades (arping, clockdiff): capget/capset direto, sem a libcap.
- RAM: `-z separate-code` e `frio.ld` (via `nula-iputils/build.rs`), mais
  `-Cforce-unwind-tables=no`. O código e os textos do arping e do clockdiff ficam em segmentos
  próprios, fora das páginas que o tracepath carrega (ver medicoes/medicoes.txt).

## Compilar
`bash build.sh` (perfil Nula + perfil enxuto, opt "s"; alvo em /tmp/ip-target).
Binário: `/tmp/ip-target/x86_64-unknown-linux-gnu/release/nula-iputils`.

## Testar (precisa de root: cria namespaces de rede próprios, nada sai da máquina)
    cd /tmp
    bash .../iputils-rs/testes/rede.sh python3 -I .../iputils-rs/testes/tracepath_casos.py
    bash .../iputils-rs/testes/rede.sh python3 -I .../iputils-rs/testes/arping_casos.py
    bash .../iputils-rs/testes/rede.sh python3 -I .../iputils-rs/testes/clockdiff_casos.py
    bash .../iputils-rs/testes/rede.sh python3 -I .../iputils-rs/testes/clockdiff_tty.py
C em NULA_C_DIR (padrão /tmp/ip-c), Rust em NULA_RS (padrão /tmp/ip-rs/nula-iputils).
`testes/rede.sh` monta, dentro de `unshare -n -m`, três namespaces ligados por pares veth (com
rotas unreachable, prohibit, blackhole e sem rota, MTUs diferentes, TTL padrão diferente) e um
/etc/hosts e /etc/resolv.conf próprios. Medir: `testes/medir.py` (taskset -c 2 hyperfine, ru_maxrss).

## Pacote
`pacotes/nula-iputils-0.1.0_1.x86_64.xbps` (sha256 ec4ed4473124f6e063f1c803d2dff64f0f5f62f799f062c9a3dd407853f3ad37).
Instala `/usr/lib/nula/iputils/bin/{nula-iputils,tracepath,arping,clockdiff}` e
`/etc/profile.d/nula-iputils.sh`. **Opt-in**: não troca nada do sistema; com `NULA_IPUTILS=1`
(no ~/.profile) a pasta entra na frente do PATH. Ou chame pelo caminho inteiro.
Sem capacidades no arquivo, igual ao Void (lá só o ping do iputils tem cap_net_raw): arping e
clockdiff precisam de root, tracepath não.
Template: `pacote/srcpkgs/nula-iputils/template`; montar sem xbps-src:
`bash pacote/fazer_xbps.sh /tmp/procps-xbps-create`.

## Limites desta máquina
- Kernel com ipv6.disable=1: IPv6 (`-6`, `::1`, tracepath6) só testado no caminho de erro.
- Sem o tipo de link dummy: a rede de teste usa só veth.
- Traduções: os testes rodam em C e C.UTF-8; o .mo do iputils (pt_BR etc.) não foi testado, mas as
  mensagens passam pelo mesmo dcgettext("iputils") do C.
