# nula-auto: leve e gamer ao mesmo tempo, sem digitar nada

Desenho do modo automático do NulaOS (Void + runit, niri, ferramentas em Rust).
PC alvo: Ryzen 5 4600G (Zen 2, APU Vega 7) + RX 580, 16 GB. Escrito em 12 dez 2026.

**Resumo em uma linha:** o `nula-gamer` vira `nula-auto`, com 4 estados (ocioso, normal, jogo, bateria),
detecção em camadas (kernel avisa o processo, compositor avisa foco e ociosidade) e entrada no modo jogo
em duas fases: o barato entra na hora, o pesado só depois de 2 s confirmando que é jogo mesmo.

---

## 1. O que já existe e o que falta

O `nula-gamer` 0.1 (pasta `nula-gamer/`) já faz a parte difícil:

- ouve o kernel pelo proc connector (netlink), sem varrer `/proc` toda hora;
- reconhece `.exe` do Wine/Proton, Steam (`reaper SteamLaunch AppId=`), gamescope e lista do usuário;
- 2 modos (eco e jogo): EPP/governor, boost, perfil e limite de energia da GPU, `scx_lavd`, nice/ionice, sysctl, pausar serviços;
- diário dos valores originais em `/run`, volta tudo até depois de crash;
- medido: troca em 17–18 ms, 3,4 MB de RAM (travada), 0 ticks de CPU parado.

O que falta pro "sem comando nenhum, nunca":

| Falta | Por que importa |
|---|---|
| Estado **ocioso** separado do uso normal | Hoje "eco" é o mesmo parado ou digitando. Parado dá pra economizar bem mais. |
| **Foco/tela cheia** | Jogo minimizado (alt-tab pro navegador) segura o modo jogo à toa. |
| **Confirmação** antes do pesado | Instalador `.exe`, launcher, crash na abertura trocam o modo e voltam. |
| **cgroups v2** | nice só mexe no jogo; o certo é baixar o resto (peso, congelar o que pode) e proteger a memória do jogo. |
| **Trocar o modo do scx sem reiniciar** | Matar e subir o `scx_lavd` a cada troca custa e deixa uma janela sem escalonador BPF. |
| **pidfd** pra saída do jogo | Se o kernel descartar eventos (ENOBUFS), a saída do jogo some; pidfd não perde. |
| **Bateria** | Pro dia que o Nula rodar num notebook. No 4600G fica desligado sozinho. |
| **Aprender com o usuário** | Se ele força "eco" com um `.exe` aberto, aquele `.exe` não é jogo. Lembrar disso. |

---

## 2. Como os outros fazem (pesquisa)

| Projeto | Como detecta | Como troca | Ponto fraco pro Nula |
|---|---|---|---|
| **Feral GameMode** | o jogo pede: `gamemoderun %command%`, `libgamemodeauto` ou suporte nativo | governor, ioprio, nice, `SCHED_ISO`, inibe tela, GPU, core pinning, scripts | é opt-in: jogo sem wrapper não ganha nada. [README](https://raw.githubusercontent.com/FeralInteractive/gamemode/master/README.md) |
| **CachyOS `game-performance`** | wrapper na opção de lançamento | `powerprofilesctl launch -p performance` + `systemd-inhibit` | também opt-in e depende de systemd + power-profiles-daemon. [fórum CachyOS](https://discuss.cachyos.org/t/what-does-setting-the-power-profile-accomplish-in-game-performance-script/27545) |
| **scx_loader `--auto`** | carga de CPU, lida a cada 1 s | sobe `scx_lavd` com CPU > 90% por 5 s, desliga com < 90% por 30 s; troca = SIGINT no processo e sobe outro | detecta "CPU cheia", não "jogo"; jogo leve nunca entra. [código](https://docs.rs/crate/scx_loader/1.1.1/source/src/main.rs), [wiki CachyOS](https://wiki.cachyos.org/pt/configuration/sched-ext) |
| **power-profiles-daemon / tuned** | nada (perfil manual) | EPP/governor por perfil; tuned é Python ("depende de 40 pacotes", Fedora) | não é automático; tuned é pesado pro Nula. [Fedora](https://fedoraproject.org/wiki/Changes/TunedReplacesPower-profiles-daemon) |
| **auto-cpufreq** | carga, temperatura, bateria em laço | governor/turbo | polling e foco em notebook, não em jogo |
| **ananicy-cpp** | "scanner baseado em evento" + varredura completa a cada `check_freq` (padrão 60 s) | nice/ionice/cgroup por regra | o CachyOS manda desligar se der travada com sched_ext. [man](https://linuxcommandlibrary.com/man/ananicy-cpp), [wiki CachyOS](https://wiki.cachyos.org/pt/configuration/sched-ext) |
| **SteamOS / gamescope-session** | a sessão inteira é de jogo | fixo | não serve pra desktop do dia a dia (não conferi fonte nova sobre isso) |

**Conclusão:** ninguém junta *detecção automática de jogo* + *foco do compositor* + *ociosidade* num daemon
leve. O GameMode é o mais completo nos ajustes, mas espera o jogo pedir. O Nula faz o contrário: descobre sozinho.
E dá pra **falar a língua do GameMode** também (ver 6.4), então jogo que já pede gamemode avisa direto.

---

## 3. Métodos de detecção: custo e latência

Números marcados **(medido)** saíram do protótipo em `detector/`, numa VM de nuvem (4 vCPU, kernel 6.18), 12 dez 2026.

| Método | CPU parado | RAM | Latência | Observação |
|---|---|---|---|---|
| Varrer `/proc` (comm + cmdline de todos) | 1,77 ms por varredura com 388 processos **(medido)**; a cada 2 s = ~0,09% de um núcleo, e acorda a CPU sempre | ~2 MB | até o intervalo inteiro (2 s) | o kernel mediu 50 ms com 8 mil PIDs e 500 ms com 100 mil. [cover letter cn_proc](https://lore.kernel.org/all/61C9FA78-37BB-4178-B118-AC143988AE19@oracle.com/T/) |
| **Proc connector (netlink)**: escolhido | **0 ticks em 60 s (medido)**, acordou 80 vezes em 60 s | **2,2–2,3 MB VmRSS (medido)** | entrega média **33–44 µs**, pior caso 3–6 ms em rajada **(medido)** | precisa de root (não-root deu EPERM no 6.18, **medido**). Pior caso: 1.750 exec/s por 30 s = **2,9–3,4% de um núcleo (medido)** |
| Filtro do kernel (`struct proc_input`, 6.6+) | — | — | — | cortou ~35% dos eventos (os FORK) **(medido)**, mas **não** baixou a CPU do daemon no teste (3,2–3,4% com filtro x 2,9% sem). Fica ligado por acordar menos, não por CPU. |
| Pré-filtro pelo `comm` | — | — | — | só lê `cmdline` se o nome curto deixa dúvida (ponto no nome, `wine*`, `reaper`, 15 letras). Baixou a rajada de 4,1% pra 3,2–3,4% **(medido)**. |
| fanotify `FAN_OPEN_EXEC` | baixo | baixo | na hora | dispara na abertura do executável e entrega um fd aberto por evento; não vê a troca de nome do Wine nem a saída. Não serve sozinho. [fanotify_mark(2)](https://man7.org/linux/man-pages/man2/fanotify_mark.2.html) |
| eBPF no tracepoint `sched_process_exec` | o menor de todos (filtra dentro do kernel) | +BPF | na hora | precisa libbpf/aya e BTF; fica pra depois, quando o Nula já carregar BPF por causa do sched_ext |
| **pidfd** do jogo | 0 | 1 fd por jogo | na hora | complemento: depois que o jogo é conhecido, a saída vem pelo pidfd, que nunca se perde |
| **niri IPC** (`event-stream`) | 0 parado (só acorda em evento de janela) | o cliente (~1–2 MB) | ms | dá `pid`, `app_id`, `is_focused`, `window_size` por janela; **não** tem campo de tela cheia, então compara o tamanho da janela com o da saída. [niri-ipc 26.4](https://docs.rs/niri-ipc/26.4.0/src/niri_ipc/lib.rs.html), [IPC do niri](https://www.mintlify.com/niri-wm/niri/features/ipc) |
| **ext-idle-notify-v1** (Wayland) | 0 | — | o tempo de ociosidade que você escolhe | o niri entrega (o swayidle usa) e respeita inibição de vídeo em tela. [protocolo](https://wayland.app/protocols/ext-idle-notify-v1), [niri #660](https://github.com/YaLTeR/niri/issues/660) |
| GPU por processo (`/proc/PID/fdinfo`, `drm-engine-gfx`) | só lido nos candidatos, por 2 s | — | 1–2 s | tempo ocupado da GPU em ns por cliente. Confirma que o candidato desenha de verdade. [DRM usage stats](https://kernel.org/doc/html/latest/gpu/drm-usage-stats.html) (conferir no PC se o amdgpu publica `drm-engine-gfx`; o nvtop lê daí) |

**Escolha:** proc connector (com filtro e pré-filtro) pra saber *que* um jogo abriu; pidfd pra saber que fechou;
niri IPC pra saber se ele *está na frente*; ext-idle-notify pra saber que você *saiu de perto*.
Todos são avisados pelo kernel ou pelo compositor: o daemon fica dormindo em `poll()` e não gasta nada parado.

---

## 4. Os estados e o que muda em cada um

Nomes dos valores conferidos na doc do kernel e no README do `nula-gamer`. Tudo que muda vai pro diário antes,
e volta igual.

| Coisa | OCIOSO | NORMAL | JOGO | BATERIA (só notebook) |
|---|---|---|---|---|
| EPP (amd-pstate ativo) | `power` | `balance_power` | `performance` | `power` (jogo na bateria: `balance_performance`) |
| Governor (se cair no acpi-cpufreq) | `powersave` | `schedutil` | `performance` | `powersave` |
| Boost da CPU | desligado | ligado | ligado | desligado |
| `scx_lavd` | **sempre rodando com `--autopower`**: segue o EPP sozinho (`power`→powersave, `balance_power`→balanced, `performance`→performance) | ← | ← | ← |
| GPU perfil | `POWER_SAVING` | `POWER_SAVING` | `3D_FULL_SCREEN` | `POWER_SAVING` |
| GPU limite de energia (RX 580) | 70% | 80% | padrão | 60% |
| cgroup do jogo | — | — | `cpu.weight` 1000, `memory.low` = o que ele usa | `cpu.weight` 1000 |
| cgroup de fundo (`nula-fundo`) | `cpu.idle` 1 | `cpu.weight` 100 | `cpu.weight` 20 + `cpu.idle` 1; **congela** (`cgroup.freeze`) só o que estiver na lista | `cpu.idle` 1 |
| Serviços pausados | os da lista "ocioso" (indexador, por ex.) | nenhum | os da lista "jogo" | os da lista "bateria" |
| `vm.compaction_proactiveness` | original | original | 0 | original |
| nice/ionice do jogo | — | — | -5 / best-effort 0 | -5 |

Por que cada um:

- **`scx_lavd --autopower`** em vez de matar e subir outro escalonador: o código do `scx_utils` lê o perfil do
  power-profiles-daemon pelo D-Bus e, se não tiver, lê `/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference`
  ([autopower.rs](https://docs.rs/crate/scx_utils/1.1.1/source/src/autopower.rs)). O Void sem ppd cai direto no sysfs.
  Ou seja: o `nula-auto` só escreve o EPP e o escalonador muda de modo sozinho, **sem reinício e sem janela sem BPF**.
  `--powersave` liga a compactação de núcleos, `--performance` desliga ([scx_lavd](https://docs.rs/crate/scx_lavd/1.1.0/source/src/main.rs)).
  **Conferir no PC:** se a cada laço ele tenta o D-Bus de novo (até 10 tentativas) quando o ppd não existe. Medir a CPU do `scx_lavd` parado; se gastar, roda com o sistema D-Bus sem o nome `net.hadess.PowerProfiles` e mede de novo, ou fixamos `--powersave`/`--performance` e trocamos reiniciando só ao entrar/sair do jogo.
- **cgroups v2**: `cpu.weight` vai de 1 a 10000 (padrão 100); `cpu.idle=1` põe o grupo inteiro em `SCHED_IDLE`;
  `memory.low` é proteção "best-effort" (só é tirada memória dele se não houver o que tirar dos outros);
  `cgroup.freeze=1` congela e `cgroup.events` mostra `frozen 1` quando terminou.
  [cgroup-v2](https://docs.kernel.org/6.16/admin-guide/cgroup-v2.html).
  No Void não tem systemd criando slices, então o `nula-auto` cria `/sys/fs/cgroup/nula-jogo`, `nula-fundo` e
  `nula-sessao` e move os PIDs (o jogo e os filhos dele vão pro `nula-jogo` no EXEC, que o proc connector já avisa).
- **Congelar** é só por lista (padrão vazia). Congelar Discord derruba a chamada de voz; congelar navegador com
  vídeo trava o vídeo. Baixar o peso pra 20 + `cpu.idle` já tira quase tudo do caminho sem quebrar nada.
- **APU (Vega 7) sem a RX 580:** CPU e GPU dividem os 65 W do pacote. Hipótese pra testar com MangoHud:
  no modo jogo em APU, EPP `balance_performance` + boost desligado pode dar **mais** FPS, porque sobra energia
  pra GPU. O `nula-auto` mede (FPS médio do MangoHud por jogo) e guarda qual foi melhor por jogo.

---

## 5. Como troca e como volta (máquina de estados)

```
           mexeu/tela ligou (na hora)
   OCIOSO <──────────────────────────── NORMAL
      └── 5 min parado (idle-notify) ──>  │  ▲
                                          │  │ 10 s sem jogo (pidfd)
            candidato a jogo (exec/comm)  │  │ ou forçado
                                          ▼  │
                          JOGO-FASE-A (barato, na hora)
                                │  2 s vivo + (usa GPU ou abriu janela)
                                ▼
                          JOGO-FASE-B (tudo)
                                │  sem foco > 30 s
                                ▼
                          JOGO-FUNDO (descongela, peso 100, EPP balance_performance)
                                │  voltou o foco
                                └──> JOGO-FASE-B
```

- **Fase A (0 ms de espera):** EPP `performance`, boost, perfil da GPU. É barato, volta em ms e ajuda o carregamento
  do jogo, que é justamente quando ele pesa. Se for falso positivo, gastou 2 s de clock alto e só.
- **Fase B (depois de 2 s confirmado):** cgroups, congelar a lista, `memory.low`, pausar serviços, sysctl.
  Isso é o que dói desfazer, então só entra com certeza.
- **Saída:** pidfd do último processo do jogo (Steam: o `reaper` vive até o jogo e os filhos fecharem, então ele é o
  marcador da sessão inteira; [Steam Reaper](https://www.github.com/sonic2kk/steamtinkerlaunch/wiki/Steam-Reaper)).
  Espera 10 s (dá tempo de reabrir depois de crash ou trocar de mapa com relançamento) e volta pro NORMAL.
- **OCIOSO → NORMAL é na hora** (mexeu no mouse = já volta). **NORMAL → OCIOSO só depois de 5 min.** Essa
  assimetria é a histerese: entrar devagar, sair rápido, nunca parece lento.
- **Jogo nunca vai pro OCIOSO**, mesmo sem mexer (cutscene, jogo com controle que o compositor não vê como atividade).

### Como evitar falso positivo

1. **Lista de não-jogo** dos `.exe` do Wine e launchers (explorer, services, setup, vc_redist, Battle.net,
   EA, Ubisoft, crash handlers...), igual ao `nula-gamer` e maior.
2. **Janela de confirmação de 2 s**: instalador/launcher que abre e fecha nem chega na fase B.
   **(medido)**: um `.exe` que viveu 401 ms foi ignorado.
3. **Usa a GPU?** No fim dos 2 s, lê `drm-engine-gfx` no fdinfo do candidato e dos filhos; se não desenhou nada,
   fica em espera (não vira jogo) e olha de novo a cada 2 s por até 1 min (jogo carregando sem desenhar).
4. **Abriu janela?** Pelo niri IPC, uma janela com `pid` do candidato ou de um filho dele (o processo que fala com
   o Wayland pode ser o filho). Qualquer um dos dois (GPU ou janela) confirma.
5. **Shader pre-cache da Steam** (`fossilize_replay`) não roda debaixo de `reaper SteamLaunch`, então não conta.
6. **Aprende**: se o usuário forçar "normal" com um candidato aberto, grava o nome em
   `/var/lib/nula-auto/nao-jogo` e nunca mais conta. Se forçar "jogo" com um processo nativo, grava em `sim-jogo`.
   Sem comando: dá pra fazer isso por um atalho no niri que chama `nula-auto alternar`.

---

## 6. Peças do sistema

### 6.1 `nula-auto` (root, serviço runit)
É o `nula-gamer` crescido. Um `poll()` com: socket do proc connector, pidfds dos jogos, socket unix de controle
e o socket da sessão. Nada de thread, nada de timer periódico (a varredura de segurança de 30 s pode virar 5 min,
porque pidfd e ENOBUFS cobrem o resto). RAM esperada: os mesmos ~2–3,5 MB.

### 6.2 `nula-auto-sessao` (usuário, sobe com o niri)
Pequeno, roda como o usuário porque o socket do niri (`$NIRI_SOCKET`) e o Wayland são da sessão. Faz duas coisas:
- `event-stream` do niri: manda pro daemon "janela focada = pid X, tamanho = tela inteira sim/não";
- `ext-idle-notify-v1` com 5 min: manda "ocioso" / "voltou".
Fala com o daemon por datagrama unix em `/run/nula-auto/sessao` (o daemon confere o UID pelo `SO_PEERCRED`).
Sem D-Bus obrigatório.

### 6.3 Comandos (só pra quem quiser; o normal é nunca usar)
`nula-auto estado | jogo | normal | auto | alternar | checar | restaurar` (os mesmos do `nula-gamer`).

### 6.4 Compatível com GameMode
Opcional: o daemon também atende o nome D-Bus do GameMode (`com.feralinteractive.GameMode`). Jogo que já chama
`libgamemode` (ou quem usa `gamemoderun` na Steam) avisa direto e pula a confirmação. Fica atrás de um
`compat_gamemode = sim` porque puxa D-Bus pro daemon. Desligue o gamemoded se ligar isso.

---

## 7. Bateria (se um dia for notebook)

Liga sozinho só se existir `/sys/class/power_supply/*/type` = `Battery`. Tirou da tomada (`online` = 0 no
adaptador; o evento vem por uevent do udev, que também é netlink, então sem polling): estado BATERIA.
Jogo na bateria entra na fase A com EPP `balance_performance` em vez de `performance` e limite de GPU menor.
No 4600G (desktop) esse estado nunca aparece.

---

## 8. Latência da troca (o que esperar)

| Trecho | Tempo | De onde |
|---|---|---|
| Kernel avisa o exec/comm | 33–44 µs média, 3–6 ms pior caso em rajada | medido no protótipo |
| Fase A aplicada (EPP + GPU) | ~17–18 ms do jogo abrir | medido no `nula-gamer` 0.1 |
| Fase B | 2 s (janela de confirmação, de propósito) | escolha do desenho |
| `scx_lavd` mudar de modo | o próximo laço dele depois do EPP mudar (sem reinício) | pelo código; medir no PC |
| Volta pro normal | 10 s depois do pidfd fechar | escolha do desenho |
| Ocioso → normal | 1 evento do compositor (ms) | protocolo |

Comparando: o `scx_loader --auto` leva 5 s pra entrar e 30 s pra sair, e só olha CPU.

---

## 9. Ordem de implementação

1. **Já feito:** protótipo do detector (`detector/`, abaixo) com filtro do kernel, pré-filtro e confirmação.
2. Levar pro `nula-gamer`: filtro do kernel, pré-filtro do `comm`, confirmação em 2 fases, pidfd. (Pequeno.)
3. cgroups `nula-jogo`/`nula-fundo` com `cpu.weight`, `cpu.idle`, `memory.low`; congelar por lista.
4. `scx_lavd --autopower` fixo + medir no PC se ele fica quieto sem power-profiles-daemon.
5. `nula-auto-sessao`: niri IPC (foco, tela cheia) + ext-idle-notify (ocioso).
6. GPU por processo (`drm-engine-gfx`) na confirmação.
7. Aprendizado (`nao-jogo`, `sim-jogo`) e o atalho `alternar` no niri.
8. Compat GameMode (opcional) e BATERIA (quando houver notebook).

---

## 10. O protótipo (`detector/`)

Rust, só `libc`, 474 linhas, binário de 351 KB (release, LTO, strip). Testado como root na VM.

    cargo build --release        # no project-files compile com CARGO_TARGET_DIR fora (a pasta é noexec)
    sudo ./nula-auto-detector --confirmar 2000 --espera 5 --medir 10
    sudo sh teste.sh ./nula-auto-detector

Resultado do `teste.sh` (`medicoes/teste-funcional.txt`):

- `Rapido.exe` que viveu 401 ms: **ignorado** (falso positivo evitado);
- `Jogo.exe`: começou depois de 1,5 s, terminou, voltou pro normal 2 s depois;
- `reaper -c ... SteamLaunch AppId=570`: reconhecido como Steam;
- processo `wine64-preload` que troca o próprio nome pra `C:\Games\Cyberpunk 2077\bin\x64\Cyberpunk2077.exe`
  (o `comm` vira `Cyberpunk2077.e`, cortado em 15): pego pelo evento COMM.

Consumo **(medido, VM 4 vCPU, kernel 6.18)**: parado 60 s = 0 ticks de CPU, 2,3 MB VmRSS, 80 acordadas;
rajada de 1.750 exec/s = 2,9–3,4% de um núcleo; varredura de `/proc` (o que ele evita) = 1,77 ms com 388 processos.
Detalhes em `detector/medicoes/`.

Limites do teste: VM sem GPU nem niri, então GPU por processo, foco e ociosidade estão só no desenho.
Os "jogos" são `sleep`, `bash` e `perl` com nome trocado.

---

## Fontes

- Proc connector, filtro por tipo de evento e números de varredura de `/proc`: [patch v6 (Oracle, jun 2023)](https://lore.kernel.org/all/61C9FA78-37BB-4178-B118-AC143988AE19@oracle.com/T/). `struct proc_input` conferido no `/usr/include/linux/cn_proc.h` da VM.
- cgroups v2: [docs.kernel.org](https://docs.kernel.org/6.16/admin-guide/cgroup-v2.html)
- DRM fdinfo: [DRM client usage stats](https://kernel.org/doc/html/latest/gpu/drm-usage-stats.html)
- fanotify: [fanotify_mark(2)](https://man7.org/linux/man-pages/man2/fanotify_mark.2.html)
- scx_loader: [código 1.1.1](https://docs.rs/crate/scx_loader/1.1.1/source/src/main.rs); modos e scxctl: [wiki CachyOS](https://wiki.cachyos.org/pt/configuration/sched-ext)
- scx_lavd `--autopower`: [main.rs](https://docs.rs/crate/scx_lavd/1.1.0/source/src/main.rs), [scx_utils autopower.rs](https://docs.rs/crate/scx_utils/1.1.1/source/src/autopower.rs)
- GameMode: [README](https://raw.githubusercontent.com/FeralInteractive/gamemode/master/README.md)
- CachyOS game-performance: [fórum](https://discuss.cachyos.org/t/what-does-setting-the-power-profile-accomplish-in-game-performance-script/27545)
- tuned x ppd: [Fedora](https://fedoraproject.org/wiki/Changes/TunedReplacesPower-profiles-daemon)
- ananicy-cpp: [man](https://linuxcommandlibrary.com/man/ananicy-cpp)
- niri IPC: [niri-ipc 26.4 (struct Window)](https://docs.rs/niri-ipc/26.4.0/src/niri_ipc/lib.rs.html), [IPC](https://www.mintlify.com/niri-wm/niri/features/ipc), [idle no niri (#660)](https://github.com/YaLTeR/niri/issues/660)
- ext-idle-notify-v1: [wayland.app](https://wayland.app/protocols/ext-idle-notify-v1)
- Steam reaper: [SteamTinkerLaunch wiki](https://www.github.com/sonic2kk/steamtinkerlaunch/wiki/Steam-Reaper)
