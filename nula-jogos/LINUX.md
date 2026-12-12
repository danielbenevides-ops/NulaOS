# Nula pra jogos no NulaOS (RX 580)

Complementa o `nula-gamer`, que já cuida do modo de jogo, do scx_lavd, do amd-pstate e do perfil de energia da RX 580. Aqui não repito a lista de melhorias do Linux, que fica na tarefa dela.

## 1. mesa-radv-nula (driver Vulkan com PGO)

É o RADV, o driver Vulkan da AMD no Mesa, compilado só pra Vulkan e otimizado com PGO. Treinei o compilador com shaders de jogos reais rodando numa Polaris simulada.

**Medido aqui, sem GPU** (shaders que o treino não viu, 15 repetições, mediana):

| build | tempo pra compilar 16 pipelines |
|---|---|
| Mesa padrão (-O2) | 57,6 ms |
| x86-64-v3 + LTO | 57,7 ms (sem ganho) |
| **PGO (o pacote)** | **53,2 ms (−7,6%)** |
| PGO + BOLT | 53,3 ms (sem ganho extra) |

O que isso quer dizer no jogo: menos engasgo na primeira vez que um efeito aparece (compilação de shader). **Não muda o FPS médio**, porque quem desenha os quadros é a placa, não esse código. O FPS só dá pra medir no teu PC.

**Como usar (opt-in, por jogo):**
```
cd linux/pacote
xbps-rindex -a mesa-radv-nula-*.xbps
sudo xbps-install --repository="$PWD" mesa-radv-nula
```
Na Steam, opções de inicialização do jogo:
```
nula-radv %command%
```
Fora da Steam: `nula-radv ./jogo`. O sistema continua usando o Mesa normal pra todo o resto.

**Como voltar:** tire o `nula-radv` das opções do jogo, ou `sudo xbps-remove mesa-radv-nula`. Nada do Mesa do sistema é trocado.

Arquivos:
- `linux/pacote/mesa-radv-nula-25.2.8_1.x86_64.xbps`: pronto, feito do Mesa 25.2.8 (o que eu consegui baixar aqui). Testado extraindo o pacote e compilando os 16 pipelines: 0 falhas.
- `linux/srcpkgs/mesa-radv-nula/template`: receita xbps-src pra 26.3.2, com o PGO em duas etapas dentro do build. Simulei o `do_build` e o `do_install` dela aqui, com o código do 25.2.8: rodou até o fim, treinou, e a lib que saiu compilou os 16 pipelines em 52,2 ms (0 falhas). Não rodei no xbps-src de verdade. Falta `xgensum -i mesa-radv-nula` pra preencher o checksum.

Por que vale subir pro 26.3: o RADV ganhou `VK_AMD_anti_lag` (menos atraso de entrada, Mesa 26.3, nov 2026) e correções de estabilidade pra Polaris.

## 1b. nula-turbo (camadas de FPS por jogo)

`linux/nula-turbo/nula-turbo`: liga, só naquele jogo, o upscaling FSR do gamescope (`--fsr 900|720`), a geração de quadros do lsfg-vk (`--gq 2|3`), o nula-radv (`--radv`) e o log do MangoHud (`--mango`). Exemplo na Steam:
```
nula-turbo --fsr 900 --gq 2 --radv %command%
```
Também: `--ccx 0|1` (prende o jogo num grupo de núcleos) e `--ntsync` (NTSYNC no Proton, precisa de kernel 6.14+ com `/dev/ntsync`; no Void, `modprobe ntsync` e o nome `ntsync` em `/etc/modules-load.d/ntsync.conf` pra ficar no boot). O Proton 11 da Valve (jul 2026) já traz NTSYNC; no GE-Proton ele liga com `PROTON_USE_NTSYNC=1`, que é o que o `--ntsync` faz. Pra instalar o GE-Proton, o ProtonUp-Qt resolve.

`--auto` (tem que ser a primeira opção) escolhe as camadas sozinho pelo jogo da Steam, pela variável `SteamAppId` que a Steam passa: `nula-turbo --auto %command%`. A lista está no `PERFIS.md`. Opção escrita depois do `--auto` manda (ex.: `--auto --fsr 720`). `--gamemode` roda pelo `gamemoderun`, se o GameMode estiver instalado.

Quanto cada um vale e o que custa em latência: `META-50.md`. Perfis por jogo: `PERFIS.md`.

### Duas GPUs no NulaOS (ainda não)
O lsfg-vk ainda não manda a geração de quadros pra Vega (está em desenvolvimento, segundo o site dele). Existe uma versão modificada que já faz isso no KDE Wayland, mas com latência alta, e o NulaOS usa o niri. Por enquanto, no NulaOS a geração de quadros roda na própria RX 580 (camada 7L do `META-50.md`). Quando o lsfg-vk soltar duas GPUs, o `nula-turbo --gq` ganha a opção.

### Agendador scx_lavd (opcional, pra testar)
O kernel 6.12+ aceita trocar o agendador de CPU sem reiniciar (sched_ext). O `scx_lavd` foi feito pela Igalia pensando em jogo no SteamOS. Rodar `sudo scx_lavd --performance` num terminal liga; Ctrl+C volta pro agendador normal na hora. A Igalia mostrou em 2024 FPS médio e 1% low iguais ou melhores que o agendador padrão, sem números em texto que eu consiga citar. Vale mais quando tem coisa rodando no fundo. Se o Void não tiver pacote, compila do repositório sched-ext/scx. Pra voltar, é só tirar das opções do jogo.

## 2. Cache de shader

O `nula-radv` já põe `MESA_SHADER_CACHE_MAX_SIZE=10G` (o padrão é 1G). Isso evita recompilar depois de jogar muitos jogos. Pra jogos da Steam, deixe o "Shader Pre-Caching" ligado também.

## 3. Destravar o ajuste da RX 580 (ppfeaturemask)

Sem isso o kernel não deixa mudar clock e tensão.

Na linha de boot (GRUB: `/etc/default/grub`, em `GRUB_CMDLINE_LINUX_DEFAULT`):
```
amdgpu.ppfeaturemask=0xffffffff
```
Depois `sudo update-grub` e reiniciar. Se der algum problema (tela piscando, travar no boot), tire o parâmetro e reinicie: volta como estava.

## 4. Undervolt

**Com LACT (interface gráfica):** procure `xbps-query -Rs lact`; se o Void não tiver, existe no Flathub. Ele mostra os estados e tem botão de reset.

**Na mão (card1 pode ser card0, veja `ls /sys/class/drm/`):**
```
cat /sys/class/drm/card1/device/pp_od_clk_voltage                 # ver a tabela atual
echo "s 7 1340 1100" | sudo tee /sys/class/drm/card1/device/pp_od_clk_voltage   # estado 7: 1340 MHz a 1100 mV
echo "c" | sudo tee /sys/class/drm/card1/device/pp_od_clk_voltage # aplicar
```
- Use o clock que a tabela mostra pro estado 7 da tua placa. Mude só a tensão.
- Desça de 25 mV por vez e teste 15 minutos de jogo.
- **Como voltar:** `echo "r" | sudo tee .../pp_od_clk_voltage` e depois `echo "c"`. Reiniciar também volta, porque nada fica gravado.

## 5. O que eu não fiz e por quê

- **Recompilar o módulo amdgpu do kernel:** o FPS não está preso nesse código. O ganho seria perto de zero e o risco de tela preta é real.
- **Mexer na BIOS da placa:** ver `WINDOWS.md`, seção de timings. Vale pros dois sistemas.
