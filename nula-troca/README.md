# nula-troca — Valorant, Siege e Warzone a partir do NulaOS

## O que roda direto no Linux hoje (dez/2026)

| Jogo | Anticheat | No Linux | Por quê |
|---|---|---|---|
| Valorant | Vanguard (kernel do Windows) | não | A Riot não tem versão pra Linux; GamingOnLinux marca como "Broken" |
| Call of Duty: Warzone | Ricochet (kernel do Windows) | não | Sem modo Linux; no Windows ainda exige TPM 2.0 + Secure Boot |
| Rainbow Six Siege X | BattlEye | não | O BattlEye tem suporte a Proton, mas a Ubisoft nunca ligou |
| Apex, Fortnite, PUBG | EAC / BattlEye | não | Estúdios desligaram ou nunca ligaram o modo Linux |
| CS2, Marvel Rivals, ARC Raiders, Naraka | VAC / outros | sim | O estúdio liberou o anticheat no Proton |

Ninguém roda os três primeiros no Linux sem burlar o anticheat, e burlar dá
ban. O NulaOS não faz isso.

## O caminho: Windows de verdade, troca em um comando

```
Nula ──nula-windows──► hiberna (tudo aberto fica salvo) ──► Windows liga direto pelo firmware
Windows ──Voltar-pro-Nula──► Nula acorda exatamente de onde parou
```

- `nula-windows`: desmonta partições FAT/NTFS, marca o Windows como próximo
  boot (BootNext, só uma vez) e roda `zzz -R` (hibernar e reiniciar, do Void).
  `--checar` diz o que falta, `-r` só reinicia sem hibernar.
- `windows/Voltar-pro-Nula.cmd`: no Windows, marca o NulaOS como próximo boot
  com o `bcdedit` e reinicia. Pede confirmação de administrador.
- `nula-sb`: Secure Boot no Nula sem trocar as chaves de fábrica.

### Por que sem trocar as chaves

Valorant e CoD exigem Secure Boot ligado no Windows. Relatos de 2026 mostram o
Vanguard recusando PCs com chaves próprias do sbctl (erro STATUS_SB_POLICY) e
o FACEIT recusando Windows que passa por outro carregador. Então:

- o firmware fica com as chaves de fábrica (Microsoft);
- o Nula liga pelo shim assinado pela Microsoft, que carrega o UKI do Nula
  assinado com a sua chave MOK;
- o Windows liga direto pelo firmware, nunca pelo shim nem pelo Nula.

Pro Windows, a máquina é igual a um PC só com Windows.

## Instalar num NulaOS já instalado

A ISO de 13/12/2026 não traz o nula-troca. Com a pasta `nula-troca` no PC:

    sudo sh nula-troca/instalar.sh

Ele instala as dependências pelo xbps, baixa o shim do Ubuntu (confere o
sha256), copia os comandos e os ganchos. Não mexe em Secure Boot, firmware
nem partição. `--simular` mostra o que faria; `--remover` tira os arquivos.

## Como ligar no PC (uma vez)

1. Windows instalado em UEFI/GPT, no outro SSD ou em outra partição.
2. No Nula: `sudo nula-sb chave && sudo nula-sb inscrever` (escolha uma senha).
3. `sudo nula-sb hibernacao` (swapfile do tamanho da RAM). Ele fica desligado no dia a dia
   e só liga na hora de hibernar, pelos ganchos `/etc/zzz.d/suspend/50-nula-hibernar` e
   `/etc/zzz.d/resume/50-nula-hibernar`. Ligado o tempo todo atrás do zram, ele deixava um
   vazamento de memória crescer até ~25 GB e travar o PC por mais de 1 minuto
   (`nula-bench/MEMORIA.md`). Hibernar por fora do `zzz` (ex.: `loginctl hibernate`)
   não liga o swapfile: use `zzz -Z` ou o `nula-windows`.
4. `sudo nula-sb montar && sudo nula-sb entrada`.
5. Reinicie. Na tela azul do MokManager: Enroll MOK → Continue → Yes → senha.
6. Na BIOS: Secure Boot ligado, modo padrão/chaves de fábrica, TPM (fTPM) ligado.
7. `sudo nula-windows --checar` e depois `sudo nula-windows`.
8. No Windows: copie `/usr/share/nula/windows/` e use `Voltar-pro-Nula.cmd`.

O gancho `/etc/kernel.d/post-install/60-nula-sb` reassina o UKI quando o kernel
atualiza.

## Troca hibernando os dois lados (14/12/2026)

- `nula-windows` hiberna o Nula e liga o Windows. O `Voltar-pro-Nula.cmd`
  agora também HIBERNA o Windows (`shutdown /h`) em vez de reiniciar, então
  os dois voltam com tudo aberto e nenhum dos dois faz boot do zero.
  `Voltar-pro-Nula.cmd -Reiniciar` faz o jeito antigo. Ele liga a hibernação
  do Windows (`powercfg /hibernate on` e `/type full`) se estiver desligada.
- Imagem do Nula em LZ4 em vez de LZO: restaura em ~3,8 s contra ~4,4 s
  (Phoronix, Linux 6.9). O `nula-sb hibernacao` põe o lz4 no initramfs, o
  `nula-sb montar` marca o UKI, e o gancho do zzz só usa LZ4 com a marca.
  Sem ela, fica no LZO, que sempre funciona.
- Cuidado: com o Windows hibernado, NÃO monte as partições NTFS do Windows
  com escrita pelo Nula. O Windows acorda achando que o disco está como ele
  deixou e pode corromper arquivos. Só leitura (`mount -o ro`) é seguro.

O piso do tempo é o POST da placa: toda troca passa por um reinício, e
nenhum sistema pula o firmware pra ligar o outro (kexec só liga Linux).

### Roteiro da BIOS (Mancer B450M-DA), pra fazer na mão

Antes, meça no Windows: Gerenciador de Tarefas > Inicializar > "Último tempo
do BIOS". A ASRock diz que placas AM4 levam 30 a 45 s do botão ao desktop.

1. Fast Boot ligado (pula testes de hardware e a espera de teclas).
2. CSM desligado (só UEFI; o Nula e o Windows já são UEFI).
3. Logo em tela cheia e espera do POST no mínimo, se a BIOS tiver.
4. Controladoras que você não usa desligadas (LAN PXE, SATA vazio).
5. Não mexa na RAM depois de estabilizar: mudar a RAM refaz o treino.
   O "Memory Context Restore" é das placas AM5 com DDR5 (MSI: 43 s → 22 s);
   não achei essa opção pra AM4.

Depois de cada mudança, confira se o F11/menu de boot ainda abre e se o
Secure Boot segue com as chaves de fábrica.

## Cuidados

- O Windows não pode escrever na partição do Nula enquanto ele dorme. Não
  instale WinBtrfs. O `nula-windows` já desmonta FAT/NTFS antes de hibernar.
- O kernel do Void não tranca hibernação com Secure Boot (config:
  `LOCK_DOWN_KERNEL_FORCE_NONE`, sem o patch das distros). Se um dia trocar
  de kernel, confira com `nula-windows --checar`.

## Testado

`teste/qemu-troca.sh` (log em `teste/log-qemu-2026-12-12.txt`): QEMU + OVMF com
Secure Boot ligado e SÓ chaves da Microsoft, shim do Ubuntu 15.8, kernel 6.8
sem a trava de lockdown (como o do Void).

- Nula liga assinado (shim → UKI com MOK); um UKI sem assinatura é barrado
  com "Security Violation".
- `nula-windows` hiberna (55 MB em 0,9 s), o firmware liga a entrada
  "Windows Boot Manager", ela volta pro NulaOS por BootNext, e o Nula acorda
  com a mesma memória. Ida e volta: 27 s no QEMU sem aceleração.
- `nula-sb chave` e `montar` rodaram (UKI com .sbat, assinatura confere).

Não testado: PC real, Windows de verdade, Vanguard/Ricochet no Windows com
MOK inscrita, `nula-sb hibernacao` num btrfs real, o script do Windows.

## Animação do ∅ na troca (14/12/2026)

Pra troca parecer mais rápida, o ∅ do NulaOS fica na tela do começo ao fim:

- **Saindo do Nula:** o `nula-windows` abre o `nula-transicao` por cima da tela
  (camada overlay do Wayland). O fundo escurece pra #050505 e o ∅ se desenha
  em traço fino #b9b9ad (~0,7 s), aí o Nula hiberna. Quando o Nula acorda, o ∅
  se abre e some (~0,65 s). Sem sessão Wayland, a troca segue sem animação.
  `NULA_SEM_ANIMACAO=1` desliga.
- **Saindo do Windows:** o `voltar-pro-nula.ps1` mostra o mesmo ∅ numa janela
  WPF antes do `shutdown /h`; ela some quando o Windows volta, com um clique
  ou depois de 2 min. `-SemAnimacao` desliga. Essa parte ainda não foi testada
  num Windows de verdade: se der erro, a troca segue sem ela.
- **No meio:** aparece o logo da placa. O Windows reusa esse logo quando acorda.
  Trocar o logo da BIOS da Mancer exigiria gravar uma BIOS modificada, que pode
  deixar a placa sem ligar; não recomendo.

Código em `transicao/` (Rust, sem libwayland); o binário pronto fica em `bin/`.
`nula-transicao demo` mostra a animação; `nula-transicao quadros PASTA` grava os
quadros em PPM.
