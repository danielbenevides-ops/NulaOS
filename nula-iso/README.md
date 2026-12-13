# nula-iso — a ISO instalável do NulaOS

Uma ISO só, BIOS + UEFI, que sobe a live e instala o NulaOS no disco.
Depois de instalado: login (tuigreet) → niri, com rede (NetworkManager),
som (PipeWire), Steam nativa com libs 32 bits, nula-gamer, nula-tune
(zram + earlyoom), volta (pontos btrfs) e acervo.

```
nula-iso/
├── construir.sh        monta a ISO com o void-mklive (rodar num Void, como root)
├── pacotes.txt         lista de pacotes ("!" = essencial)
├── pos-mklive.sh       ajustes dentro da ISO (repo local, login automático da live)
├── VERSAO              versão do pacote nula-base
├── base/               arquivos do pacote nula-base (vira .xbps no build)
│   ├── usr/libexec/nula/nula-instalar-sh   instalador antigo em shell (reserva)
│   ├── usr/bin/nula-sessao      abre o niri com dbus (e copia as configs padrão pro ~/.config)
│   ├── usr/bin/nula-atualizar   ponto de volta + xbps-install -Su
│   ├── usr/bin/nula-boas-vindas guia de atalhos na 1ª sessão (Super+F1 abre de novo)
│   ├── usr/share/nula/niri/config.kdl   config padrão do niri (tema escuro)
│   ├── usr/share/nula/{waybar,mako,fuzzel,foot,gtk}/   barra, notificações, menu, terminal, GTK escuro
│   ├── usr/share/nula/fundo.jpg papel de parede (floresta na neblina, gerado por arte/fundo-floresta.py; o antigo é fundo-morros.png)
│   ├── etc/sv/nula-greetd       login (greetd + tuigreet)
│   ├── etc/sv/nula-auto         instalação automática (só com disco NULAAUTO)
│   └── etc/pipewire/...         liga wireplumber e pipewire-pulse
├── repo/               pacotes prontos: nula-gamer 0.3.0, nula-tune, nula-volta, nula-instalar, acervo
└── teste/
    ├── testar-vm.sh            teste da ISO de ponta a ponta (instala e confere)
    ├── instalador-em-vm.sh     teste só do instalador, com qualquer raiz Linux
    └── ppm2png.py              print da tela da VM
```

## Construir

```sh
sudo SERIAL=1 ./nula-iso/construir.sh NulaOS-teste.iso   # pra VM (console na serial)
sudo ./nula-iso/construir.sh NulaOS.iso                 # pro PC
```

O script confere cada pacote do `pacotes.txt` no mirror antes de começar:
se faltar um essencial ele para; se faltar um opcional ele avisa e segue
(a lista fica em `/tmp/nula-iso/faltando.txt`).

Segundo estágio: os pacotes marcados com `+` no `pacotes.txt` (Steam e as
bibliotecas de 32 bits) entram na ISO quando o repositório nonfree/multilib
sincroniza. Se não sincronizar, o build segue sem eles, grava a lista em
`/etc/nula/segundo-estagio.txt` e o sistema instalado baixa tudo sozinho no
primeiro boot com internet (serviço `nula-segundo-estagio`, log em
`/var/log/nula-segundo-estagio.log`). `ADIAR=0` faz faltar virar erro. Os apps do `flatpaks.txt` (Heroic, que não
tem pacote no Void) também vão pra esse primeiro boot, vindos do Flathub.

O `construir.sh` aplica o `mklive-nula.patch` na cópia do void-mklive: tira o
memtest86+, só desempacota as ferramentas de boot e monta a partição UEFI com
mtools (precisa de `mtools`, `dosfstools` e `xorriso` no PC que constrói). O log
inteiro do mklive fica em `$TRABALHO/mklive.log`.

## Instalar

Grave a ISO num pendrive, boote, abra um terminal (Super+Enter) e rode
`sudo nula-instalar` (senha da live: `voidlinux`). Ele pergunta disco, nome,
usuário, senha, fuso e teclado, e pede pra digitar `APAGAR` antes de mexer.
O instalador é o `nula-instalar` em Rust (pasta `nula-instalar/` na raiz do
repo, pacote em `repo/`); no fim ele guarda o ponto de volta 1, a instalação
limpa. O antigo em shell fica em `/usr/libexec/nula/nula-instalar-sh`.

Layout do disco: GPT com BIOS boot (1 MiB), EFI FAT32 (512 MiB) e btrfs com
zstd no resto, subvolumes `@` (raiz), `@home`, `@log` e `@cache`. O GRUB vai
na EFI com o nome NulaOS (e na cópia padrão `EFI/BOOT/BOOTX64.EFI`) e também
no setor de boot BIOS. O os-prober põe o Windows no menu se estiver em outro disco.

Decisões tomadas por padrão (dá pra mudar depois):
- root sem senha de login; administração com `sudo` (usuário no grupo wheel);
- relógio em hora local por padrão (no modo interativo ele pergunta se tem Windows; com Windows a hora não pula);
- xbps em C do Void (o xbps em Rust do NulaOS segue opcional); por isso o
  ponto de volta antes de atualizar vem do `nula-atualizar`, não do gancho;
- runit como init (o Nulit segue opcional, e o runit em Rust fica fora).

## Testar

```sh
./nula-iso/teste/testar-vm.sh NulaOS-teste.iso /tmp/teste-nula
```

Instala sozinho numa VM UEFI e depois confere, no primeiro boot: UEFI, raiz
btrfs em `@`, serviços (dbus, elogind, NetworkManager, login, nula-gamer),
rede, `xbps-install -Sun`, niri rodando e respondendo, barra (e de pé com a
config do NulaOS), guia de boas-vindas, notificações (mako), config do niri e
do foot válidas, som (wireplumber, pactl, saída de áudio), Steam e Vulkan 32 bits,
xwayland-satellite, nula-gamer, `volta criar/listar` e acervo. Resultado em
`resultado.txt`, print da tela em `tela.png`.

## Sem pendrive: pelo SSD secundário (windows/)

`windows/preparar-ssd.ps1` roda no Windows: apaga só o SSD que você escolher
(recusa o disco do Windows), cria nele uma partição FAT32 de 4 GB com o nome
`VOID_LIVE`, copia a ISO pra ela (a ISO traz `EFI/BOOT/BOOTX64.EFI` na árvore
pra isso), liga o boot na RAM e marca o NulaOS só pro próximo boot
(`bcdedit /set {fwbootmgr} bootsequence`). Na live, o `nula-instalar` sugere
esse SSD, apaga a partição da live junto (ela já está na RAM), recusa disco
com NTFS sem confirmação, põe o Windows no menu do GRUB e tira a entrada
"NulaOS instalador" da NVRAM. Passo a passo em `windows/LEIA-ME.md`; o
script e o LEIA-ME vão junto no artefato `NulaOS-iso`. Teste em VM:
`teste/testar-ssd-vm.sh` (job `testar-ssd` do workflow).
