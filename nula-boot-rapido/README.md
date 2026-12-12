# nula-boot-rapido

Três coisas pra o Nula gastar o mínimo com a placa-mãe:

1. **Reinício por kexec.** O `reboot` carrega o kernel novo na memória e pula direto pra ele: sem
   POST, sem treino de RAM, sem firmware, sem GRUB. Funciona com o Nulit (dentro do PID 1) e com o
   runit (hook em `/etc/runit/shutdown.d`; o `90-kexec.sh` do próprio Void faz o `kexec -e`).
2. **Boot direto.** Ao ligar, a placa abre o kernel do Nula direto (UKI em
   `/boot/efi/EFI/Nula/nula.efi`), primeira opção do BootOrder, sem GRUB e sem menu. A cada kernel
   novo o hook `/etc/kernel.d/post-install/60-nula-boot-direto` refaz o UKI e guarda o anterior
   como "NulaOS (anterior)". O GRUB continua instalado como reserva (F11/F12 na placa).
3. **Botão de ligar suspende** (suspend-to-RAM). Desligar de verdade só por comando (`poweroff`,
   `nulit desligar`) ou segurando o botão 4 s.

**Estado:** testado só em máquina virtual (QEMU sem KVM, OVMF). Nada rodou no Void nem no PC ainda.
Roteiro pro PC: [`ROTEIRO-PC.md`](ROTEIRO-PC.md).

## Do zero, o firmware não dá pra pular

Ligar a máquina sempre passa pelo firmware da placa (não existe coreboot pra AM4). O que dá:
- **reiniciar** sem ele (kexec);
- **ligar** com o mínimo dele: Fast Boot, Memory Context Restore, CSM desligado, sem GRUB;
- **não desligar**: o botão suspende, e voltar do S3 não refaz o POST.

## Números (emulação, não é o teu PC)

QEMU TCG (sem KVM), OVMF, `-smp 2 -m 1024`, kernel 6.8 genérico sem initramfs, Nulit como init,
mediana (mín–máx). `resultados/resumo.txt` e `resultados/logs/`.

| reinício | do reboot ao sistema de pé |
|---|---|
| pela placa (OVMF) | 9,31 s (8,11–11,64) |
| kexec, carregando o kernel na hora | 8,31 s (7,34–8,96) |
| kexec com `carregar_cedo = sim` | **6,48 s** (5,88–6,75) |

| ligar a frio | firmware + carregador até o kernel começar |
|---|---|
| UKI direto | 5,22 s |
| GRUB com timeout 0 | 5,26 s |
| GRUB com timeout 5 (o padrão do Void) | 9,96 s |

| botão de ligar | tempo |
|---|---|
| aperto até suspenso | 0,19–0,21 s |
| acordar até o sistema responder | 0,28–0,55 s (2 medidas; resume pelo SeaBIOS, ver abaixo) |

**Por que a VM subestima o ganho.** O firmware da VM (OVMF) não treina RAM nem procura
dispositivo de verdade: "pula" em ~4,7 s só porque é emulado. Já o kexec faz conta de hash
(SHA-256 do kernel, duas vezes), que a emulação deixa umas 20–40x mais lenta. No PC é o contrário:
- custo do kexec lá: SHA-256 genérico deu 230 MB/s neste Xeon de 2,1 GHz
  (`testes/sha256_generico.c`); kernel + initramfs do Void ~35 MB → ~0,15 s por passada, umas
  0,3 s no total (0,15 s com `carregar_cedo`);
- o que ele pula: o POST inteiro da B450, normalmente vários segundos.
O número que vale é o do teu PC: `nulit kexec status` mostra "último reinício: X s".

**UKI x GRUB:** na VM, GRUB com timeout 0 empata com o UKI. O ganho que é certo é tirar o menu de
5 s do Void; no hardware, o GRUB lendo o kernel do ext4 pelo firmware ainda deve custar um pouco,
mas isso não foi medido.

## Proteção contra tela preta (RX 580)

O amdgpu tem histórico de não reinicializar bem depois de kexec (ex.:
[kexec 2021](https://lists.infradead.org/pipermail/kexec/2021-February/021987.html),
[amd-gfx 2025](https://lists.freedesktop.org/archives/amd-gfx/2025-June/126320.html)). Por isso:

- todo reinício por kexec põe `nula.kexec=1` na linha do kernel e deixa a marca
  `/var/lib/nulit/kexec-pendente`;
- no boot seguinte, a marca só some quando toda placa de vídeo (classe PCI 0x03) tem um card DRM;
- se a GPU não voltar em `prazo_gpu_s` (30 s), o kexec é desligado e a máquina reinicia pela placa
  sozinha (`se_gpu_falhar = reiniciar`);
- se travar e você religar no botão, o boot seguinte vem sem `nula.kexec=1` com a marca ainda lá:
  o kexec é desligado também;
- `sudo nulit kexec ligar` religa.

Testado na VM: sem driver de vídeo carregado, o Nulit esperou 20 s, desligou o kexec, reiniciou
pela placa, e o boot seguinte mostrou "desligado sozinho: a placa de vídeo não voltou depois do
kexec" (`resultados/logs/gpufalha.log`).

Também: depois de um kexec a tela fica preta até o amdgpu subir (o framebuffer do firmware não
existe mais). É esperado.

## Comandos

```sh
nulit kexec                 # status: modo, próximo kernel, se está carregado, último reinício
nulit kexec ligar|desligar
nula-reiniciar              # reboot (kexec se ligado)
nula-reiniciar --placa      # reboot pela placa (trocar de sistema, menu de boot)
nula-reiniciar --bios       # reinicia direto na configuração da placa (útil com Ultra Fast Boot)
nula-boot-direto gerar [versão] | cadastrar | status
```

Config: `/etc/nulit/reinicio.conf` (kexec), `/etc/default/nula-boot-direto` (UKI),
`/etc/elogind/logind.conf.d/10-nula-botao.conf` (botão).

`carregar_cedo = sim` deixa o kernel do próximo reinício já carregado depois do boot. Custa a RAM
do kernel + initramfs (~20–40 MB) o tempo todo, por isso vem desligado. Se sair kernel novo, ele
percebe e carrega de novo na hora do reboot.

## Botão de ligar

- Com elogind (o padrão do Nula): `HandlePowerKey=suspend`, `HandlePowerKeyLongPress=ignore`.
- Com acpid: o INSTALL troca, no `/etc/acpi/handler.sh` do Void, a linha `shutdown -P now` do botão
  por `/usr/libexec/nula-botao` (guarda o original em `handler.sh.nula-orig`; o REMOVE devolve).
  O `nula-botao` ignora o que chega até 3 s depois de acordar: o mesmo aperto vira dois eventos
  (PBTN e LNXPWRBN) e o aperto que acorda também chega como evento. Visto na VM.
- Numa placa de mesa, o S3 de verdade é `deep`: se `cat /sys/power/mem_sleep` não marcar
  `[deep]`, ponha `mem_sleep_default=deep` na `LINHA` de `/etc/default/nula-boot-direto`.

## Como foi testado

- `testes/montar_vm.sh` monta um disco GPT (ESP FAT + raiz ext4) com busybox, Nulit, nula-acpid e
  efibootmgr; `testes/vm/` tem os serviços e scripts do convidado; `testes/rodar.py` roda o QEMU e
  marca cada linha do console com o tempo do host; `testes/resumo.py` faz as contas.
- `efi`: dentro da VM, `nula-boot-direto gerar` (sem ukify: modo EFISTUB, a linha vai na entrada)
  + `cadastrar` criou "NulaOS" (Boot0003) em primeiro; rodar de novo não gravou nada na NVRAM;
  `nula-reiniciar --placa` voltou com `BootCurrent: 0003`. O UKI (modo ukify) foi gerado no host e
  é o que o OVMF abre nos outros testes.
- Suspender: o resume do S3 com OVMF não volta nesta VM (fica rodando sem saída); com SeaBIOS
  (`--direto`) volta. Depois do primeiro resume o relógio do convidado quase para na emulação, então
  só deu pra medir um ciclo por execução.
- `bios`: `nula-reiniciar --bios` gravou `OsIndications`, a VM reiniciou e ficou na tela de
  configuração do OVMF (o sistema não subiu de novo em 48 s; a tela de configuração não sai na
  serial). O `od -j` do busybox não lê no efivarfs, por isso o script lê o arquivo inteiro.

## Não testado

- PC de verdade, RX 580 e amdgpu depois de kexec;
- Void de verdade: o hook do runit, o `kexec -e` do `90-kexec.sh`, o hook de kernel com dracut e o
  `ukify` do Void;
- elogind com o `10-nula-botao.conf`;
- `nula-reiniciar --bios` na placa de verdade (na VM funcionou, ver acima).
