# PROGRESSO — iputils-rs (nula-iputils)

Referência: iputils **20250605** (o do Void), fonte do arquivo do Ubuntu
(`iputils_20250605.orig.tar.xz`, sha256 2343570656f3cfc191eedd887fd8b5b78f68d0b68e59f2d45b17209cdcfd35a3;
tracepath.c, arping.c, clockdiff.c, iputils_common.c/h, meson.build e meson_options.txt conferidos
byte a byte com os da tag 20250605 em raw.githubusercontent.com/iputils/iputils). O github.com
(tarball) está bloqueado nesta sessão. Compilado como no Void em /tmp/ip-cbuild (meson,
`-DUSE_IDN=false -DBUILD_MANS=false -DBUILD_HTML_MANS=false`, buildtype plain, CFLAGS
`-O2 -pipe -mtune=generic -fstack-clash-protection -D_FORTIFY_SOURCE=2`, LTO, libcap-dev do Ubuntu),
binários stripados em /tmp/ip-c.

Máquina: VM com kernel 6.18 e **ipv6.disable=1** (não existe IPv6 nem em namespace novo) e sem
o tipo de link `dummy` (CONFIG_DUMMY desligado). Por isso: IPv6 só no caminho de erro, e a rede de
teste usa só pares veth (testes/rede.sh).

## 1. tracepath — FEITO (13/12)
- `nula-iputils/src/tracepath.rs`, mesma lógica do tracepath.c, linha por linha.
- Saída pelo stdio da glibc (c.rs): mesmo buffer, mesmo error(), mesmo close_stdout. Main do C
  (#![no_main]): com `>&-` o socket pega o fd 1 como no C (sai "write error" sem motivo, igual).
- Testes: `bash testes/rede.sh python3 -I testes/tracepath_casos.py` → **1040/1040 iguais**
  (104 casos x 2 locales x 5 modos de saída + tracepath4/6 + cano fechado + salto sem resposta).
  Tempos normalizados (só o número antes de "ms").
- Medição (núcleo 2): tempo igual dentro do ruído (≈1 ms, quase tudo é exec e kernel);
  RSS igual ao C (2044–2048 KB no -V, 2236 no -n 127.0.0.1, 2364 com DNS reverso).
- Ajustes pra RAM: `-z separate-code` no link (o rust-lld começava o código no meio de uma
  página: +4 KB); chamar as mesmas funções da libc que o C fortificado (__printf_chk,
  __fprintf_chk, dcgettext, __isoc23_strtol): com printf/fprintf comuns o processo tocava 64 KB a
  mais da libc (o kernel mapeia a libc em blocos de 64 KB). O ld do binutils puxava a libgcc_s
  (+104 KB), por isso fica o rust-lld. opt "s": opt 3 dá +68 KB de RSS e o mesmo tempo.
- **Ligada.**
- Depois (com arping e clockdiff no mesmo binário) o tracepath subiu 16 KB de RSS; consertado com o
  frio.ld (ver seção 4). Teste de novo com o binário final: 1040/1040.

## 2. arping — FEITO (13/12)
- `nula-iputils/src/arping.rs`, porte do arping.c: socket de pacote, netlink (RTM_GETROUTE) pra
  achar a interface, getifaddrs, signalfd + timerfd + poll, mesmas mensagens e códigos de saída.
- Capacidades sem a libcap: capget/capset direto (mesma sequência de limit/modify/drop do C).
- Testes: `bash testes/rede.sh python3 -I testes/arping_casos.py` → **878/878 iguais**: erros e uso,
  uid 65534 (sem permissão), -c, -w, -i, -D, -U, -A, -b, -q, -f, -s, -I (inclusive vazio), respostas
  de verdade do namespace r e do outro lado do par vx0/vx1, quadros ARP montados à mão
  (testes/injeta_arp.py: pedido em broadcast e unicast, quadro curto, op errado, IP errado, DAD com
  resposta "for"), SIGINT/SIGTERM/SIGQUIT no meio, cano fechado, argv0 com caminho. Só os números
  de tempo ("0.031ms") normalizados.
- Medição: tempo igual (≈16 ms nos casos de rede, que é espera do próprio arping; 0,88–0,90 contra
  0,92–0,93 ms no -V/-x); RSS **~100 KB menor** que o C (2192–2200 contra 2292 KB; sem libcap).
- **Ligada.**

## 3. clockdiff — FEITO (13/12)
- `nula-iputils/src/clockdiff.rs`, porte do clockdiff.c (BSD-3-Clause): ICMP timestamp, -o/-o1 com
  opção IP timestamp, modo interativo (terminal), drop_rights com capset + setuid.
- Testes: `bash testes/rede.sh python3 -I testes/clockdiff_casos.py` → **506/506 iguais** (só contra
  127.0.0.1/localhost do namespace; os outros destinos param antes de mandar pacote). Normalizado só
  o número de segundos da 1ª coluna. Mais `testes/clockdiff_tty.py`: 3/3 iguais no modo interativo
  (pty, TZ=UTC, só HH:MM:SS trocado).
- Sem caso de sinal: em ~2,5% das rodadas os dois (C 7/300, Rust 8/300) esperam 1 s por uma
  resposta fora da janela, então um sinal no meio pega um e não o outro por sorte.
- Medição: tempo igual ou melhor (0,95–0,97 contra 1,00–1,03 ms no -V/-x); RSS 20–30 KB menor.
- **Ligada.**

## 4. Binário único e RAM (frio.ld) — FEITO (13/12)
- Problema: com as três ferramentas no binário (36 KB), o tracepath ficou +16 KB acima do C. O kernel
  mapeia o arquivo em blocos de até 64 KB por segmento, então o código do arping/clockdiff entrava na
  RAM do tracepath.
- Conserto: funções do arping/clockdiff com #[link_section = "nula_frio"], textos com csf!/trf!
  (seção "nula_frio_ro"), e `nula-iputils/frio.ld` (INSERT AFTER .bss) põe essas seções em
  segmentos próprios; mais -Cforce-unwind-tables=no. O build.rs passa -z separate-code e o frio.ld.
  tracepath voltou a 2236 KB (= C). Binário: 42.320 bytes.

## 5. Pacote — FEITO (13/12)
- `pacote/srcpkgs/nula-iputils/template` (do_build enxuto, opt "s"), `pacote/fazer_xbps.sh`,
  `pacote/FERRAMENTAS` (tracepath, arping, clockdiff).
- `pacotes/nula-iputils-0.1.0_1.x86_64.xbps` + SHA256SUMS. Instala em /usr/lib/nula/iputils/bin
  (nula-iputils + links), opt-in com NULA_IPUTILS=1 (/etc/profile.d/nula-iputils.sh).
- Sem setcap (no Void só o ping do iputils tem cap_net_raw). Depende de glibc>=2.38 (__isoc23_strtol).
