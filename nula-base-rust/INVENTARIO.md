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
| procps-ng | 4.0.6 | 1800 | opt-in (pgrep, pkill, pidwait, pidof, pmap, ps, vmstat, w, free, uptime, pwdx) | **nula-procps 0.5.0** (nosso, `procps-rs/`, perfil enxuto + binários pequenos nula-free/nula-uptime/nula-pwdx), comparado com o 4.0.6 compilado como no Void | sim nas 11 ligadas | pgrep e pkill 2,8x mais rápidos, ps -ef 2x e −2,6 MB, w 25% e −0,57 MB, free/uptime/pwdx −160 a −310 KB; sysctl no binário mas sem link (+40 KB de RAM); kill vem do util-linux; slabtop/tload/top/watch ficam em C |
| util-linux | 2.41.4 | 3439 | opt-in (dmesg, mountpoint + 23) | **nula-dmesg/nula-mountpoint** (`dmesg-rs/`) e **nula-utillinux 0.2.0** (`utillinux-rs/`: getopt, rev, namei, whereis, findmnt, column, setsid, flock, look, taskset, ionice, renice, chrt, uuidparse, mcookie, cal, kill, hexdump/hd, rename, uuidgen, logger, lsmem) | sim nas 25, opções raras passam pro C | iguais ao C 2.39 e ao 2.41 compilado (chrt, uuidparse, cal e as 6 da leva 11); todas mais rápidas e 0,6 a 2 MB a menos; findmnt 5x em tabela grande; lscpu, lsblk, lsns, lslocks, mount, agetty, fdisk etc. ficam em C |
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
| iputils (tracepath, arping, clockdiff) | 20250605 | 121 | **opt-in** | **nula-iputils 0.1.0** (nosso, `iputils-rs/`) | sim nos testes (2424 casos iguais) | um binário só de 42 KB; NULA_IPUTILS=1 põe /usr/lib/nula/iputils/bin no PATH; sem capacidades, como no Void; mesma RAM do C ou menos |
| traceroute | 2.1.6 | 158 | C | trippy não é drop-in | — | |
| iw | 6.17 | 324 | C | nenhum | — | |
| wpa_supplicant | 2.12.2 | 3767 | C | nenhum; rustls-libssl não carrega (18 símbolos faltando) | — | |
| ethtool | 7.1 | 734 | C | nenhum | — | |
| kmod | 34.2 | 253 | opt-in (lsmod, modinfo, depmod, modprobe só consulta) | **nula-kmod 0.1.0** (nosso, `kmod-rs/`) | sim, só consulta (carregar/remover passa pro kmod C) | iguais ao C 34.2 compilado como no Void; depmod −34 MB de RAM, modprobe -c 1,2x mais rápido, lsmod/modprobe −0,1 a −0,4 MB, modinfo empata; o boot continua usando o C |
| eudev | 3.2.14 | 10854 | C | nenhum | — | boot depende dele |
| acpid | 2.0.34 | 125 | **Rust (novo)** | nula-acpid (nosso) | sim nos testes | serviço nula-acpid; desligar o acpid antes |
| kbd | 2.9.0 | 1300 | C | nenhum | — | |
| e2fsprogs | 1.47.2 | 1504 | opt-in (lsattr, chattr, filefrag) | **nula-e2fs 0.1.0** (nosso, `e2fs-rs/`) | sim nas 3 ligadas; -V e tradução passam pro C | iguais ao C 1.47.2 compilado como no Void (151 mil comparações); 1,06x a 1,43x mais rápidos e −1,2 a −1,9 MB de RAM; e2label só leitura no binário sem link; mkfs/tune2fs/e2fsck/resize2fs/debugfs/dumpe2fs ficam em C (alto risco) |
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
- Leva 9 (13/12): nula-procps 0.4.0 (+pkill, pidwait, pidof, pmap, w), nula-utillinux (16 ferramentas do util-linux) e nula-kmod (lsmod, modinfo, depmod, modprobe só consulta). Tudo opt-in.
- Perfil enxuto (13/12, `perfil/nula-enxuto.sh`: std recompilada, panic=immediate-abort): adotado em todos os nossos (acpid, which, gzip, ping, dmesg, mountpoint, lspci, procps, util-linux, kmod e, no branch, o runit). Agora todos gastam menos RAM que o C, menos o sysctl (sem link) e o runit (9% acima do C, 21% abaixo da versão anterior). Também conserta saída com disco cheio ou cano fechado, que dava SIGILL.
- Leva 11 (13/12): nula-utillinux 0.2.0 (+kill, hexdump/hd, rename, uuidgen, logger, lsmem), nula-iputils (tracepath, arping, clockdiff) e nula-e2fs (lsattr, chattr, filefrag). Tudo opt-in, já no perfil enxuto. lscpu e dumpe2fs ficam em C.
