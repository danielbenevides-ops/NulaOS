# base-system do Void: o que é C e o que já tem em Rust (12/12/2026)

Fonte das versões: templates do void-packages (master, 12/12/2026), em `base-system` 0.114.
Tamanho instalado: **aproximado, do pacote equivalente do Ubuntu 24.04** (o mirror do Void
está bloqueado neste ambiente). Serve pra ordem de grandeza, não é o número do Void.

Legenda do estado: **Rust** = já trocado no NulaOS; **opt-in** = pacote pronto mas desligado
por padrão; **imaturo** = existe em Rust, mas não serve como troca hoje; **C** = sem substituto
que preste; **dados** = não é código.

| pacote | versão | ~KB (Ubuntu) | estado | substituto em Rust | drop-in? | risco / observação |
|---|---|---|---|---|---|---|
| coreutils | 9.4 | 6944 | **Rust** | uutils 0.13 (overlay no PATH) | quase | cp/mv/rm ficam em C (ver nula-rust) |
| xbps | 0.60.7 | n/d | **Rust** | os 16 xbps-* nossos | sim (E2E 35/35) | falta rodar no Void de verdade |
| sudo | 1.9.17p2 | 3472 | **Rust** | sudo-rs | sim pro uso comum | sem plugins/LDAP |
| runit | 2.3.1 | 510 | **Rust (novo)** | nula-runit (nosso) | sim nos testes | comparado com o 2.1.2 do Ubuntu; runit-rs/ fica só no branch nula-base-rust (fora do main) |
| runit-void | 20250212 | (scripts) | **parcial (novo)** | halt, pause, vlogger no nula-runit | sim nos testes | seedrng (485 linhas, cripto) e os scripts de boot ficam |
| (dep) bzip2/libbz2 | 1.0.8 | 79 | **opt-in** | libbzip2-rs (nula-bzip2-rs) | sim | 141 KB contra 79 KB |
| (dep) zlib | 1.3 | n/d | **opt-in** | zlib-rs | sim | rever shlib-provides fora do caminho padrão |
| grep | 3.12 | 344 | opt-in | uutils grep 0.2 | quase | -i/-v/-w/-o 3 a 6x mais lentos |
| findutils | 4.10.0 | 552 | opt-in | uutils findutils 0.11 | quase | -cnewer errado, xargs -t imprime o ambiente todo |
| sed | 4.10 | 340 | imaturo | uutils sed 0.3 | não | `{s/a/b/}` sem `;`, `\b`, backref no locale C |
| diffutils | 3.12 | 452 | imaturo | uutils diffutils 0.6 | não | sem -r/-w/-b/-i/-B; 170x mais lento |
| procps-ng | 4.0.6 | 1800 | opt-in (pgrep, free, uptime, vmstat, ps) | **nula-procps** (nosso, `procps-rs/`); resto: uutils procps 0.0.1, imaturo | pgrep/free/uptime/vmstat/ps: sim | iguais ao C 4.0.4 nos testes; pgrep 1,5 a 1,9x mais rápido, vmstat 15–30% e −0,7 MB, ps 1,7–1,9x e −2,2 MB (só fora do terminal e nas opções comuns; o resto passa pro ps do C); pwdx feito mas sem ganho (sem link); pkill/pidwait/top/kill etc. ficam em C |
| util-linux | 2.41.4 | 3439 | opt-in (dmesg, mountpoint) | **nula-dmesg** e **nula-mountpoint** (nossos, `dmesg-rs/`); resto: uutils util-linux 0.0.1, imaturo | dmesg e mountpoint: sim, só leitura | dmesg igual ao C 2.39 nos testes, 3 a 5x mais rápido em log grande; mountpoint igual, mesmo tempo e −0,37 MB; mount/agetty/fdisk etc. ficam em C |
| bash | 5.3 | 1900 | imaturo | brush 0.5 | não | 2698/3583 testes, 2,8x mais lento |
| dash (/bin/sh) | 0.5.12 | 187 | C | nenhum | — | brush 8x mais lento que dash em laço |
| gawk | 5.4.2 | 1736 | C | nenhum (frawk não é compatível) | — | |
| less | 710 | 309 | C | minus/ov não são drop-in | — | |
| tar | 1.35 | 720 | C | nenhum maduro | — | |
| gzip | 1.15 | 244 | **opt-in (novo)** | nula-gzip (nosso, sobre zlib-rs) | sim nos testes | 1,8x a 4x mais rápido; -6 sai 2,9% maior; ver base-rs/ |
| file | 5.46 | 63 | C | nenhum (libmagic) | — | |
| which | 2.25 | 224 | **opt-in (novo)** | nula-which (nosso) | sim nos testes | ver base-rs/ |
| shadow | 4.8.1 | 2419 | C | nenhum | — | mexe em senha: alto risco |
| openssh | 10.6p2 | 2101 | C | nenhum (russh é biblioteca) | — | segurança: não trocar |
| dhcpcd | 10.5.3 | 514 | C | nenhum maduro | — | |
| iproute2 | 7.1.0 | 3033 | C | nenhum | — | |
| iputils (ping) | 20250605 | 121 | **Rust (novo)** | nula-ping (nosso) | sim nos testes | entra via alternatives; ping6 aponta pro mesmo |
| traceroute | 2.1.6 | 158 | C | trippy não é drop-in | — | |
| iw | 6.17 | 324 | C | nenhum | — | |
| wpa_supplicant | 2.12.2 | 3767 | C | nenhum; rustls-libssl não carrega (18 símbolos faltando) | — | |
| ethtool | 7.1 | 734 | C | nenhum | — | |
| kmod | 34.2 | 253 | C | nenhum maduro | — | boot depende dele |
| eudev | 3.2.14 | 10854 | C | nenhum | — | boot depende dele |
| acpid | 2.0.34 | 125 | **Rust (novo)** | nula-acpid (nosso) | sim nos testes | serviço nula-acpid; desligar o acpid antes |
| kbd | 2.9.0 | 1300 | C | nenhum | — | |
| e2fsprogs | 1.47.2 | 1504 | C | nenhum | — | sistema de arquivos: alto risco |
| btrfs-progs | 6.11 | 4953 | C | nenhum | — | idem |
| xfsprogs | 6.19.0 | 2996 | C | nenhum | — | idem |
| f2fs-tools | 1.17.0 | 583 | C | nenhum | — | idem |
| dosfstools | 4.2 | 232 | C | nenhum maduro | — | idem |
| pciutils | 3.14.0 | 182 | opt-in (só lspci) | **nula-lspci** (nosso, `pci-rs/`) | sim, menos `-H`, `-q/-Q` e acesso por porta de I/O | igual ao C nos testes; setpci e update-pciids continuam em C |
| usbutils | 019 | 321 | C | nenhum maduro | — | |
| nvi | 1.81.6 | 637 | C | nenhum vi compatível | — | |
| mdocml (man) | 1.14.6 | 1388 | C | nenhum | — | |
| ncurses | 6.6 | 422 | C | nenhum drop-in | — | |
| glibc | 2.41 | 13429 | C | relibc não é drop-in | — | base de tudo |
| libgcc | (gcc) | 197 | C | — | — | runtime do compilador |
| linux | 6.18 | n/d | C | — | — | kernel |
| base-files, man-pages, tzdata, iana-etc, glibc-locales, wifi-firmware, void-artwork, removed-packages | | | dados | — | — | não é código |

## Resumo
- Em Rust no NulaOS: coreutils, xbps, sudo e agora **runit + halt/pause/vlogger** (+ zlib e bzip2 opt-in).
- Opt-in pronto: grep, findutils, libbz2.
- O resto ou não tem substituto, ou é imaturo, ou é arriscado demais (senha, SSH, disco, boot).
- Novos (base-rs/): which, gzip, ping, acpid. seedrng fica em C por enquanto (cripto).
