# Roteiro pro teu PC (B450M-DA, Ryzen 5 4600G, RX 580)

Uns 15 minutos. Os nomes mudam de marca pra marca; procure pelo sentido.

## 1. BIOS (DEL na hora de ligar)

Em ordem de quanto tempo cada um tira:

1. **Memory Context Restore = Enabled** (em AMD CBS → UMC → DDR4 Common Options, ou "Advanced →
   AMD CBS"). A placa para de treinar a RAM em todo boot. Em AM4 isso costuma ser o maior pedaço do
   tempo de firmware. Se ficar instável com XMP, volte pra Auto.
2. **Fast Boot = Enabled.** Se tiver "Ultra Fast", pode usar: pra entrar na BIOS depois, rode
   `nula-reiniciar --bios` (a placa abre a configuração sozinha, sem precisar do DEL).
3. **CSM = Disabled** (só UEFI). Precisa disso pro boot direto. A RX 580 tem GOP (UEFI) na grande
   maioria; se a tela ficar preta só durante o POST, volte o CSM e me avise.
4. **Boot logo / Full Screen Logo = Disabled** e **"Wait for F1 if error" = Disabled**.
5. **Desligar o que não usa:** LAN Option ROM / Network Stack / PXE, porta serial/COM, controlador
   SATA extra (ASMedia) se não tiver disco nele, e o áudio da placa se você usa só o da GPU/USB.
6. **Secure Boot = Disabled** (o kernel do Void não é assinado; sem isso o kexec recusa).
7. Se aparecer **"ACPI Sleep State"**: S3. (ErP pode ficar como está.)

Salve (F10) e ligue o Nula.

## 2. No Nula

```sh
sudo xbps-install -R <repo local> nula-boot-rapido   # puxa nulit, kexec-tools, efibootmgr, ukify
sudo nula-boot-direto gerar && sudo nula-boot-direto cadastrar
sudo nula-boot-direto status      # "NulaOS" tem que ser o primeiro do BootOrder
```

O GRUB continua instalado: se algo der errado, aperte F11/F12 (menu de boot da placa) e escolha
ele, ou "NulaOS (anterior)".

## 3. Medir

```sh
sudo nula-reiniciar --placa     # reinício normal, passando pela placa
nulit kexec status              # linha "último reinício: X s (placa)"
sudo nula-reiniciar             # reinício por kexec
nulit kexec status              # "último reinício: Y s (kexec)"
```

A conta vai do reboot até o sistema de pé, com ±1 s (o relógio vem do RTC da placa).
Botão de ligar: aperte, espere apagar, aperte de novo e cronometre até a tela voltar.

## 4. Se a tela ficar preta depois de um reinício por kexec

Não precisa fazer nada: em 30 s o Nula percebe que a RX 580 não voltou, desliga o kexec e
reinicia pela placa sozinho. Se travar de vez, segure o botão 4 s; no boot seguinte ele também
desliga o kexec. Pra tentar de novo depois: `sudo nulit kexec ligar`.
