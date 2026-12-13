# Progresso: teste do perfil enxuto (13/12)
Temporários em /tmp/enx-*. Núcleo 2 só pra medir.
- [x] base-rs: which (enx s), gzip e ping (enx 3) adotados, 0.1.0_2, xbps feitos. Ver base-rs/medicoes 13/12 b
- [x] dmesg-rs: dmesg (enx 3) e mountpoint (enx s) adotados, 0.1.0_2, xbps feitos
- [x] pci-rs: lspci (enx 3) adotado, 0.1.0_2, xbps feito
- [x] utillinux-rs: enx 3 adotado, 0.1.0_2, xbps feito (sha256 434abb24...)
  - [x] retomada (sessão reiniciou): conferidos .xbps/SHA256SUMS/README/medicoes de base, dmesg e pci (ok)
  - [x] /dev/full, 2>/dev/full, >&- contra o C: sem SIGILL (o código não usa print!/eprint!).
        Achado (já existia, não é do enxuto): o Rust ignorava erro de escrita no stderr; o C sai
        com CLOSE_EXIT_CODE (getopt 3, outros 1). Divergiam: getopt -o a -- -z 2>/dev/full (C 3, Rust 1),
        mcookie -f /nao 2>&- (C 1, Rust 0), setsid /nao/existe 2>/dev/full (C 1, Rust 127).
        Consertado em comum.rs (STDERR_FALHOU no eprint_bytes, conferido no close_stdout).
        Depois do conserto: 37 comandos x 5 modos x (C, atual, s, 3) iguais.
  - [x] recompilados atual/s/3 com o conserto (/tmp/enx-ul-build.sh)
  - [x] testes/ de novo com enx 3: 29210/29226 iguais (só -V), igual à versão anterior (enx s não precisou: rejeitado)
  - [x] medir (/tmp/enx-ul-medir.py, núcleo 2; resultado /tmp/enx-ul-med.txt). RSS com 5 rodadas
        tinha ruído de ±150 KB; refeito com menor de 40 (/tmp/enx-ul-rss40.py -> /tmp/enx-ul-rss40.txt).
        enx s: menos RAM, mas mais lento nos casos pesados (findmnt -s 45 vs 35,5 ms; cal -n 2,76 vs 2,15;
        uuidparse 10,9 vs 9,7; column grande 25,3 vs 23,8) -> não.
        enx 3: RAM <= atual em todos os 30 casos (até -400 KB), tempo igual ou melhor; column grande
        ficou na dúvida (ruído com carga 4,8): 6 rodadas alternadas empataram (26,1 vs 26,1 ms) e o
        callgrind dá 1,4% menos instruções -> ADOTAR enx 3.
  - [x] template (do_build enxuto opt 3 + crt-static, rev 2), build.sh, fazer_xbps.sh 0.1.0_2, .xbps novo
        (binário testado = /tmp/enx-ul-3, sha256 59023b65...), SHA256SUMS, README, medicoes, PROGRESSO.md
- [x] kmod-rs: enx 3 (std 3, crate s) adotado, 0.1.0_2, xbps feito (sha256 903225f1...)
  - [x] compilados atual/s/3 (pacote: /tmp/enx-km-*, teste com NULA_KMOD_C: /tmp/enx-kmt-*)
  - [x] testes com enx s: lsmod 838/838, modinfo 4606/4606, depmod 536/536, modprobe 2086/2086
  - [x] testes com enx 3: lsmod 838/838, modinfo 4606/4606, depmod 536/536, modprobe 2086/2086
  - [x] /dev/full, 2>/dev/full, >&- (lsmod com /proc falso, modinfo, modprobe, depmod): igual ao C nas 3 versões
  - [x] 1ª medição (/tmp/enx-km-medir.py: C 34.2 / atual / s / 3, núcleo 2, RSS menor de 20) -> /tmp/enx-km-med.txt
        RAM: enx s e 3 sempre menores (-100 a -250 KB). Tempo: modprobe -c com enx 3 4,08±0,58 vs 3,62.
        callgrind: modprobe -c enx 3 +11% instruções (extend_from_slice e o closure "linha" do
        index.rs::dump_at deixaram de ser embutidos com a std recompilada); enx s +5% (Vec::reserve).
  - [x] conserto em index.rs: junta() e linha() com #[inline(always)] e reserve só quando falta espaço.
        Agora modprobe -c: atual 22,31 M instruções, s 22,26 M, 3 21,98 M. Recompilado (/tmp/enx-km-build.sh).
  - [x] testes de novo com enx 3 (código mudou): lsmod 838/838, modinfo 4606/4606, depmod 536/536, modprobe 2086/2086
  - [x] 2ª medição -> /tmp/enx-km-med2.txt; casos perto refeitos em 6 rodadas alternadas
        (/tmp/enx-km-alterna.sh -> /tmp/enx-km-alterna.txt): tudo empatado. RAM -100 a -250 KB.
  - [x] template (do_build enxuto, rev 2), fazer_xbps.sh 0.1.0_2, .xbps novo (binário = /tmp/enx-km-pb/3,
        sha256 14d08a88...), SHA256SUMS, README, medicoes, PROGRESSO.md
- [x] SIGILL nas ferramentas já adotadas (achado do procps): conferido >/dev/full, 2>/dev/full, >&-, 2>&- e cano
      fechado contra o C (/tmp/enx-escrita.sh + /tmp/enx-escrita-casos.txt, 31 comandos x 5 modos = 155 casos)
  - [x] 0.1.0_2: 104/155 iguais, 20 com SIGILL (gzip -V/--help/-L/-l, dmesg --help/-V, ping -V/-h, erros com
        2>/dev/full, ping com cano fechado). Também: a std reabre fd 1/2 fechados como /dev/null, então >&- sumia.
  - [x] conserto: src/saida.rs (mesmo arquivo em nula-gzip, nula-ping, nula-dmesg, nula-mountpoint): print!/eprint!
        sem pânico, erro guardado, construtor .init_array vê fd fechado; saída final igual ao C em cada um.
        Depois: 152/155 (os 3 são o texto do ping -h, diferença antiga).
  - [x] testes de novo: teste_gzip.sh e teste_ping.sh (raw e dgram) iguais à 0.1.0_2; dmesg compara 854/854,
        fuzz 4800/4800, mountpoint 759/759. Tempo e RAM iguais (ruído de 1 página).
  - [x] revisão 3 (templates), fazer_xbps*.sh, .xbps 0.1.0_3 de gzip, ping, dmesg, mountpoint (velhos tirados;
        which e acpid intactos), SHA256SUMS, README, medicoes (base-rs 13/12 c, dmesg-rs 13/12 b)
  - [x] which: sem SIGILL; lspci 0.1.0_2: 41/50 iguais, os 9 são só o texto do help (códigos iguais) -> sem conserto
