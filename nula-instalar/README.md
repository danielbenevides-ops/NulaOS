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
5. **initramfs** (dracut, sem hostonly)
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
