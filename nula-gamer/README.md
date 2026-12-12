> **0.3.1:** publica os jogos abertos em `/run/nula-gamer/jogos` (uma linha `PID NOME` por jogo, troca atômica, vazio sem jogo, apagado ao sair). Quem lê: `nula-pausa` e o caçador de engasgos.
>
> **Branch `nula-gamer-leve`, versão 0.3.0.** O que mudou e os números medidos estão em
> `pesquisa/README.md`. Testes: `CARGO_TARGET_DIR=/tmp/t cargo build --release && bash teste/teste.sh && bash teste/teste-rodada2.sh`.
> O texto abaixo é o README do nula-gamer original.

# nula-gamer 0.1.0

O NulaOS fica no **modo eco** o tempo todo e entra no **modo jogo** sozinho quando um jogo abre
(qualquer `.exe` do Wine/Proton, jogo da Steam, gamescope ou um nome que você listar).
Quando o último jogo fecha, espera 10 s e volta pro eco. Tudo que ele muda volta ao valor de antes,
até se o daemon cair (diário em `/run/nula-gamer/originais`).

Feito pro PC do Dani: Ryzen 5 4600G (Zen 2, Renoir), RX 580 (Polaris, amdgpu + RADV), 16 GB.

## O que muda em cada modo

| Coisa | Eco (padrão) | Jogo |
|---|---|---|
| CPU com amd-pstate ativo | EPP `balance_power` | EPP `performance` |
| CPU com acpi-cpufreq | governor `schedutil` | governor `performance` |
| Boost da CPU | não mexe (dá pra desligar no eco) | ligado |
| GPU nível | `auto` | `manual` (clock continua variando) |
| GPU perfil | `POWER_SAVING` | `3D_FULL_SCREEN` |
| GPU limite de energia | 80% do padrão | padrão de fábrica |
| Escalonador | normal do kernel (EEVDF) | `scx_lavd --performance` (se o kernel tiver sched_ext) |
| Prioridade do jogo | – | nice -5 e ionice best-effort 0 em todas as threads |
| `vm.compaction_proactiveness` | original | 0 |
| Serviços de fundo | rodando | pausados os que você listar |

Fixo nos dois modos (sysctl): `vm.max_map_count = 1048576`. Também vem regra udev e
`modules-load` pro `ntsync`.

Tudo isso se muda em `/etc/nula-gamer.conf` (comentado em português).

## Comandos

    nula-gamer estado      # modo atual e jogos detectados
    nula-gamer jogo|eco    # força um modo
    nula-gamer auto        # volta a detectar sozinho
    nula-gamer checar      # mostra o que achou de CPU/GPU, perfis da placa, ntsync, sched_ext
    nula-gamer restaurar   # devolve os valores originais (o finish do runit já faz isso)
    sv hup nula-gamer      # recarrega a config

## Como funciona por dentro

- Rust, só a crate `libc`. Binário de 459 KB (release, LTO, strip).
- Não fica varrendo: ouve o kernel pelo *proc connector* (netlink), que avisa cada `exec`, troca de nome
  e saída de processo. Uma conferida de segurança em `/proc` a cada 30 s. Sem netlink, cai pra varredura a cada 2 s.
- Arquitetura defensiva: uma instância só (`flock`), `mlockall` (não vai pro zram no meio do jogo),
  diário dos valores originais gravado antes de cada escrita, erro em um ajuste vira aviso e o resto segue.
  Quando a biblioteca `nula-defensivo` ficar pronta, dá pra trocar essas partes por ela.
- Ordem certa na GPU: põe `manual` antes de escrever o perfil (exigência do amdgpu), conferido com strace.

## Testado na nuvem (11 dez 2026)

Máquina Ubuntu 24.04, kernel 6.18, sem GPU. Testado contra um sysfs de mentira montado igual ao do PC
(12 threads com `amd-pstate-epp`, RX 580 com a tabela de perfis do Polaris e hwmon com limite de energia).
Scripts em `teste/`.

- `teste/teste.sh`: **35/35** em 3 rodadas seguidas. Cobre eco no início, jogo do Windows abrindo,
  jogo fechando (com a espera), Steam (`reaper SteamLaunch`), `explorer.exe` do Wine não contando,
  comando de forçar modo, crash com `kill -9` + `restaurar`, segunda instância recusada e saída limpa.
- Troca de eco pra jogo: **17 a 18 ms** depois do jogo abrir.
- `teste/medir.sh`, consumo do daemon:
  - RAM: **3,4 MB** (tudo travado na RAM; só 484 KB são dados, o resto é o próprio binário e a libc).
  - CPU parado 60 s: **0 ticks** (nenhum).
  - CPU com 194 programas abrindo por segundo durante 60 s: 0,52 s, ou seja **0,9% de um núcleo**
    num caso extremo (compilação pesada). Num desktop normal fica perto de zero.
- `cargo test`: 3/3 (config, regras de detecção, tabela de perfis do Polaris).
- Pacote `pacote/nula-gamer-0.1.0_1.x86_64.xbps` (309 KB) feito com o `xbps-create` em Rust do NulaOS.

## O que só dá pra testar no PC do Dani

1. Se o 4600G sobe com `amd-pstate` (Zen 2 usa CPPC por memória compartilhada e precisa da opção
   **CPPC** ligada na BIOS, em AMD CBS). Se não subir, o daemon usa o governor do `acpi-cpufreq` sozinho.
   Rode `nula-gamer checar` e olhe `driver=`.
2. Se a RX 580 aceita os perfis e o limite de energia de verdade, e se voltar pra `auto` mantém o perfil `POWER_SAVING`.
3. `scx_lavd` (precisa kernel com `CONFIG_SCHED_CLASS_EXT` e o pacote do scx) e `/dev/ntsync`.
4. FPS e consumo de verdade: veja `ROTEIRO-TESTE.md`.
5. Instalar o .xbps num Void de verdade (`xbps-rindex` + `xbps-install`). O mirror do Void é bloqueado na nuvem.
   O template em `srcpkgs/nula-gamer/` também ainda não rodou num xbps-src.

## Pesquisa: o que mais rende nesse hardware

Com fonte, e o que ficou de fora do daemon:

- **amd-pstate + EPP** (maior ganho de economia na CPU): modos `active`/`passive`/`guided`, EPP de
  `performance` a `power` em `cpufreq/energy_performance_preference`. A doc só garante "alguns Zen 2".
  [kernel: amd-pstate](https://docs.kernel.org/admin-guide/pm/amd-pstate.html).
  Recomendado no cmdline do Nula: `amd_pstate=active`.
- **GPU amdgpu**: `power_dpm_force_performance_level`, `pp_power_profile_mode` (só com `manual`),
  `hwmon/power1_cap` em microwatts. [kernel: amdgpu power](https://docs.kernel.org/gpu/amdgpu/thermal.html).
  **Contrapartida concreta pra economizar de verdade: undervolt da RX 580.** Com
  `amdgpu.ppfeaturemask=0xffffffff` no cmdline, o `pp_od_clk_voltage` aceita `s nível clock voltagem`.
  Polaris costuma rodar estável bem abaixo da voltagem de fábrica e isso corta consumo e calor sem perder FPS.
  Não automatizei porque cada placa aguenta um valor: precisa ir testando no PC.
- **scx_lavd**: escalonador feito pra jogo, mira o 1% low. Na apresentação da LPC 2024, no Steam Deck,
  gastou 16% menos energia no Tomb Raider que o EEVDF (o FH5 deu empate).
  [LPC 2024: scx_lavd](https://lpc.events/event/18/contributions/1713/attachments/1425/3058/scx_lavd-lpc-mc-24.pdf).
- **NTSYNC** (kernel 6.14+, Wine 11, Proton): contra o fsync a diferença de FPS é pequena e muda de jogo pra jogo;
  o ganho que aparece é tempo de carregamento (The Last of Us: menos de 5 s contra mais de 120 s).
  [teste no fórum do CachyOS](https://discuss.cachyos.org/t/proton-cachyos-ntsync-and-fsync-comparison-update/7932),
  [permissão 0666 no kernel](https://lkml.iu.edu/hypermail/linux/kernel/2502.1/10882.html). Vale ligar, não esperar milagre.
- **vm.max_map_count = 1048576**: padrão do Fedora pra jogos do Wine (DayZ, Hogwarts Legacy, CS2).
  [Fedora](https://www.fedoraproject.org/wiki/Changes/IncreaseVmMaxMapCount).
- **RADV no Polaris**: o Mesa 27 liga FP16 por padrão no GFX8 com VKD3D-Proton, o que faz mais jogos D3D12
  novos rodarem na RX 580. Use Mesa recente. [Phoronix](https://phoronix.com/news/Mesa-RADV-GFX8-FP16-Gaming).
- **split lock**: `kernel.split_lock_mitigate=0` só existe em CPU Intel; o Zen 2 não tem, então ficou de fora.
- **gamemode**: não precisa junto, o nula-gamer já faz o mesmo papel. Se instalar, desligue o governor dele pra não brigar.
- **gamescope**: o daemon detecta. No RX 580, gamescope com FSR (`-F fsr`) rendendo abaixo da resolução da tela
  é o jeito mais barato de ganhar FPS em jogo pesado.
- **Kernel do Nula** (sugestão pra configurar): `CONFIG_NTSYNC=m`, `CONFIG_SCHED_CLASS_EXT=y`,
  `PREEMPT_DYNAMIC` com `preempt=full` pra testar contra o padrão, THP em `madvise` (o padrão).
