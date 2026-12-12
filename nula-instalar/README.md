# nula-instalar — instalador do NulaOS no terminal (Rust)

Reescrita em Rust do `nula-iso/base/usr/bin/nula-instalar` (shell). Faz o
mesmo layout e lê o mesmo arquivo `--auto`, então o serviço `nula-auto` e os
testes da ISO continuam iguais.

```
sudo nula-instalar               # pergunta tudo no terminal
sudo nula-instalar --auto ARQ    # respostas num arquivo (VM, nula-auto)
nula-instalar --plano ARQ        # mostra o que faria, sem mexer em nada
```

## O que faz

1. **particiona**: GPT com BIOS boot (1 MiB), EFI (512 MiB) e o resto pra raiz
2. **formata**: FAT32 na EFI, btrfs (zstd:1, noatime) com `@`, `@home`, `@log`, `@cache`
3. **copia** a live pro disco (tar | tar, com o Rust no meio mostrando GiB e MB/s)
4. **configura**: fstab por UUID, hostname, fuso, teclado, idioma, usuário no
   grupo wheel, root travado, sudo e polkit pro wheel, login (tuigreet)
5. **initramfs** (dracut): por padrão **só deste PC** (`--hostonly`), menor e mais rápido; `INITRAMFS=generico` ou "n" na pergunta gera o que boota em qualquer PC
6. **GRUB** UEFI + BIOS, `rootflags=subvol=@`, raiz por UUID (confere no fim)
7. **serviços** do runit (nula-oom no lugar do earlyoom quando os dois existem)
8. **ponto de volta 1**: snapshot só leitura da instalação limpa em `@volta/1`
   (pelo `volta`; sem ele, pelo btrfs-progs no mesmo formato)

## O que mudou em relação ao shell

- **Perguntas no terminal** com lista numerada de discos (tamanho, modelo,
  removível, "em uso"), sugere o primeiro disco livre, pergunta de novo quando
  a resposta é inválida (usuário, nome do PC, fuso com `?` mostrando os do
  Brasil), senha sem eco e repetida, resumo antes de apagar e só segue com
  `APAGAR` digitado.
- **Checa antes de apagar**: disco existe e é bloco, não está montado (nem o
  pendrive da ISO), tem pelo menos 16 GiB, programas necessários existem,
  senha sem `:`, fuso existe. O arquivo `--auto` não é rodado como shell: é
  lido como `CHAVE=valor`, então `$(...)` vira texto e é recusado.
- **Se falhar no meio**, desmonta tudo sozinho (o shell deixava montado).
- **Tempo de cada passo** no log (`tempo [N] ...`) e um resumo no fim.
- **Ponto de volta 1** já sai do instalador: `volta voltar 1` volta pra
  instalação limpa (o `/home` fica). `PONTO_VOLTA=0` desliga.
- A senha vai pro `chpasswd` pelo stdin e não aparece no log.

Continua chamando os programas de sempre (sgdisk, mkfs, mount, tar, chroot,
dracut, grub-install): o Rust organiza, confere e mede; particionar e
formatar sem eles seria reescrever o gptfdisk e o mkfs.btrfs.

## Testes

- `cargo test`: 18 testes (arquivo --auto, nomes, fuso, lsblk, partições
  nvme/sda, montagens, fstab, grub, rc.conf, locales, greetd).
- `teste/instalar-em-vm.sh <raiz-live> [pasta] [auto|tui]`: QEMU + OVMF, com
  uma raiz Linux qualquer fazendo de live. `auto` instala, confere subvolumes,
  fstab, grub e o ponto 1, estraga a raiz, roda `volta voltar 1` e boota o
  disco até o login. `tui` responde as perguntas pelo terminal, com erros de
  propósito.

Resultados em `teste/resultados/`.

## Initramfs só deste PC

Padrão desde a 0.2.1 (escolha do Dani). O instalador gera o initramfs com
`dracut --hostonly` e deixa `/etc/dracut.conf.d/10-nula-este-pc.conf`, pra
continuar assim quando o kernel atualizar. O root vem da linha do GRUB
(`hostonly_cmdline=no`), então o `volta voltar` continua funcionando.

O preço: o disco não sobe fácil em outro PC (outra controladora de disco, outra
placa). Antes de mover o disco ou trocar a placa-mãe:

    sudo nula-instalar --initramfs generico   # boota em qualquer PC
    sudo nula-instalar --initramfs pc         # volta pro só deste PC

Se esqueceu e o disco não boota no PC novo: boota a ISO, monta o @ e roda o
mesmo comando no chroot (é o que o teste em VM faz).

Na VM (QEMU sem KVM, kernel 6.8): initramfs 22 MB → 14 MB, passo do initramfs
77 s → 70 s, instalação 167 s → 158 s. Num PC de verdade o dracut leva poucos
segundos de qualquer jeito, então o ganho maior é o initramfs menor no boot.
