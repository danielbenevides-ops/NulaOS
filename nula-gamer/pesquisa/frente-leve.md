# Frente "leve": NulaOS mais leve parado e no dia a dia (sem piorar jogo)

Pesquisa de 12 dez 2026. Tudo aqui é **novo** em relação ao `nula-gamer`, `nula-tune`, `nula-jogos` e às 505 melhorias
do `RUST-MELHORIAS.md` (conferi pelos títulos `####`). Onde uma ideia encosta num item que já existe, eu cito o número dele.

**Onde medi:** máquina de nuvem, VM Firecracker, 4 vCPU Xeon, 16 GB, kernel 6.18, **sem GPU**, zram só com lz4/lzo
(o kernel daqui não tem zstd no zram). Nada aqui foi medido no Ryzen 5 4600G nem na RX 580: o que é desses dois é
**estimativa com fonte** ou **conta tirada do código do driver**. Scripts e saídas em `medicoes/`.

**Achado de bônus sobre o kernel do Void** (conferido no `x86_64-dotconfig` do linux6.18 e 6.12 no void-packages):
`CONFIG_SCHED_CLASS_EXT` está **desligado**, então o `scx_lavd` do modo jogo não sobe no kernel padrão do Void; precisa do
kernel próprio do Nula. Já vêm ligados: `LRU_GEN_ENABLED=y` (MGLRU), `DAMON_RECLAIM=y`, `WQ_POWER_EFFICIENT_DEFAULT=y`,
`SND_HDA_POWER_SAVE_DEFAULT=1`, `HZ=1000` com `NO_HZ_FULL=y`, THP em madvise, zswap desligado por padrão.
[void-packages linux6.18 config](https://github.com/void-linux/void-packages/tree/master/srcpkgs/linux6.18/files)

---

## Ranking (ganho ÷ esforço)

| # | Ideia | Ganho | Medido? | Esforço | Risco |
|---|---|---|---|---|---|
| 1 | Detector de MCLK preso na RX 580 + modeline CVT-RB pro niri | ~6 W contra ~27 W na placa parada, se o monitor cair no caso | conta do driver medida aqui; watts com fonte | baixo | médio |
| 2 | `checar` conferir se a CPU entra no C6 (C-state fundo) | Vcore parado 0,4–0,5 V contra ≥0,82 V; vários watts | estimado com fonte | baixo | baixo |
| 3 | Terceiro modo "ocioso" (ninguém mexendo há 5 min) | soma dos itens 4, 8 e corte de boost/EPP quando ninguém vê | estimado | médio | baixo |
| 4 | Mandar pro zram a RAM dos serviços parados (process_madvise) | 2 GiB parados viraram 0,8 GiB: **+1,15 GB livres** | **medido** | médio | médio |
| 5 | ext4 com `commit=60` (o `dirty_writeback` sozinho não adianta) | **26 → 4 escritas por minuto** no disco com log ligado | **medido** | baixo | médio |
| 6 | MGLRU `min_ttl_ms=1000` | acaba com o travamento por thrashing quando a RAM enche | doc do kernel | baixo | baixo |
| 7 | `nula-gamer acordadas`: quem mais acorda a CPU | diagnóstico; **10–13 ms** por varredura de 410 processos | **medido** | baixo | nenhum |
| 8 | Folga de timer (timerslack) grande nos serviços de fundo no eco | **−9%** de acordadas com 5 ms, **−28%** com 20 ms | **medido** (parcial) | baixo | baixo |
| 9 | Só 2 agetty em vez dos 6 do Void | −4 processos, **~1,5 MB** de PSS | **medido** | baixo | nenhum |
| 10 | Trocar o earlyoom por gatilho PSI dentro do nula-gamer | −1 acordada/s, −0,33 MB PSS, −1 processo | **medido** | médio | médio |
| 11 | Áudio: `power_save` 10 no eco e 0 no jogo | tira estalo/atraso do som no jogo; eco continua economizando | estimado | baixo | baixo |

Testados e **não** recomendados (detalhes no fim): DAMON_RECLAIM ligado direto (custa ~1,7% de um núcleo o tempo todo),
`vm.dirty_writeback_centisecs` sozinho (efeito zero medido), KSM (nada no desktop pede mesclagem), `vm.stat_interval`.

---

## 1. Detector de MCLK preso + modeline CVT-RB (o maior ganho possível parado)

**O problema.** A RX 580 só pode trocar o clock da memória durante o *blanking vertical* da tela (o intervalo entre um
quadro e outro). Se o modo do monitor tem blanking curto, o driver trava a memória no máximo (2000 MHz) pra não piscar.
O item 101 cobre o caso de **dois monitores**; este é o caso de **um monitor só** de 75/144/165 Hz, que é exatamente o
setup de quem joga.

- RX 580 num monitor 1440p: **6,3 W a 60 Hz** (MCLK 300 MHz) contra **26,6 W a 75 Hz** (MCLK preso em 2000 MHz),
  tensão do núcleo 750 → 950 mV. [drm/amd #1412](https://gitlab.freedesktop.org/drm/amd/-/issues/1412)
- Alex Deucher (AMD): o driver só troca MCLK no blanking; se o blanking do modo é curto, MCLK fica alto; a saída é
  alongar o blanking no modeline. [bug 214071](https://lists.freedesktop.org/archives/dri-devel/2022-March/348871.html)
- Usuário com modeline novo: MCLK de ~1,2 GHz para ~400 MHz e de 45–50 W para 25–30 W.
  [gist Rend0e](https://gist.github.com/Rend0e/3bddac4285dc1f4fbe303f326f36f6cc)

**A regra exata (lida no código do kernel, não é chute).** `smu7_hwmgr.c`, função `smu7_vblank_too_short`: Polaris
"kicker" (Polaris 20 = RX 580) com GDDR5 precisa de **≥ 450 µs** de blanking; abaixo disso `disable_mclk_switching`.
[smu7_hwmgr.c](https://github.com/torvalds/linux/blob/master/drivers/gpu/drm/amd/pm/powerplay/hwmgr/smu7_hwmgr.c)
O padrão CVT-RB (reduced blanking v1) tem por definição blanking mínimo de 460 µs, então **qualquer modo CVT-RB passa**.

**Medido aqui** (`medicoes/vblank.py`, conferi que o 1080p60 sai igual ao CVT-RB oficial, 138,50 MHz 2080×1111):

| Modo | Blanking | Resultado na RX 580 |
|---|---|---|
| 1080p144 de EDID apertado (332,75 MHz, 2080×1111, exemplo típico) | 194 µs | MCLK preso |
| 1080p60 CEA (148,5 MHz, 2200×1125) | 667 µs | ok (explica o "a 60 Hz funciona") |
| CVT-RB 1080p144 → 346,50 MHz | 462 µs | ok |
| CVT-RB 1080p165 → 401,00 MHz | 462 µs | ok |
| CVT-RB 1440p144 → 604,25 MHz | 464 µs | ok, mas só por DisplayPort (HDMI 2.0 vai até 600 MHz) |

**O que fazer.**
1. No `nula-gamer`, aproveitar a conferida de 30 s que já existe: no eco, se `pp_dpm_mclk` estiver no nível de cima
   e `gpu_busy_percent` < 5% por 60 s seguidos, gravar aviso no log e no `estado`. Custo: duas leituras de sysfs a cada 30 s.
2. `nula-gamer checar` lê o EDID em `/sys/class/drm/card*-*/edid` (timing detalhado), calcula o blanking do modo atual
   com a fórmula `(vtotal − vdisplay) × htotal ÷ pclk` e, se der < 450 µs, imprime a linha pronta pro niri
   (`modeline 346.50 1920 1968 2000 2080 1080 1083 1088 1157 "+hsync" "-vsync"`). O niri aceita `modeline` no bloco
   `output` desde a 25.11. [niri: Outputs](https://niri-wm.github.io/niri/Configuration:-Outputs.html)
3. Modo fixo (o mesmo no eco e no jogo): não tem troca de modo nem tela preta quando o jogo abre.

**Plano B** se o modeline não pegar (HDMI no limite, monitor recusa): no eco, usar uma taxa da própria lista do EDID que
passe na conta (ex.: 120 Hz), e 144 Hz só no jogo, pelo `niri msg output`. Custa ~1 s de tela preta na troca.

**Risco.** Modo fora do EDID pode não funcionar ou piscar em alguns monitores (os docs do niri avisam). Testar com o
monitor do Dani; se piscar, volta. Não muda nada no jogo além de o pixel clock ser 4% maior.

## 2. Conferir o C6 da CPU no `nula-gamer checar`

**O que fazer.** Ler `/sys/devices/system/cpu/cpu*/cpuidle/state*/{name,time}` duas vezes com 10 s de intervalo, parado, e
mostrar quanto tempo o 4600G ficou no estado mais fundo (no Zen 2 com `acpi_idle` é o C2, que é o CC6). Se der perto de
0%, avisar: ligar **Global C-State Control** e deixar **Power Supply Idle Control** em *Low Current Idle* (ou Auto) na BIOS.

**Ganho.** Com C6 desligado ou "Typical Current Idle", o Vcore parado nunca cai abaixo de ~0,82 V; no padrão cai pra
0,4–0,5 V. [Launchpad #1690085](https://bugs.launchpad.net/ubuntu/+source/linux/+bug/1690085/comments/340).
Em watts não achei medição confiável pro Zen 2 desktop: estimo alguns watts no pacote. Muita placa vem com C-state
desligado por causa de guias de "otimização"; por isso o aviso.

**Risco.** Nenhum (só lê). O único efeito colateral conhecido é antigo: Ryzen 1ª geração travando parado no Linux,
que não é o caso do Renoir.

## 3. Terceiro modo: "ocioso"

**O que fazer.** O `swayidle` (o item 319 já usa ele pra apagar a tela) chama `nula-gamer ocioso on` depois de 5 min sem
mexer e `nula-gamer ocioso off` no `resume`. O daemon nunca entra em ocioso com jogo aberto, e o niri bloqueia o ocioso
sozinho quando um vídeo está tocando (idle-inhibit do mpv/Firefox). No ocioso:

- EPP `power` e boost desligado (o daemon já sabe mexer nos dois; só um terceiro conjunto de valores).
- Item 4 (RAM dos serviços parados pro zram) roda aqui, quando ninguém vai sentir o custo.
- Opcional: `power_dpm_force_performance_level = low` na RX 580 (opt-in: pode piscar nos casos do item 1).
- `ocioso off` volta pro eco na hora (é só escrita em sysfs, milissegundos).

**Ganho.** Estimado: corta os picos de boost de coisas de fundo (atualizações, indexação) quando ninguém está olhando.
Sem número confiável pro 4600G: medir com `turbostat` ou wattímetro na tomada.

**Risco.** Baixo. Se o swayidle não rodar, nada muda.

## 4. RAM dos serviços parados vai pro zram antes de precisar (process_madvise)

**O problema.** Com swappiness 180 o kernel prefere mandar memória parada pro zram, mas **só quando a RAM aperta**,
e isso costuma acontecer bem na hora em que o jogo carrega: o kswapd e a recuperação direta competem com o carregamento.

**O que fazer.** O daemon, com `pidfd_open` + `process_madvise`, marca de fora a memória anônima dos processos parados:

- A cada 10 min no eco: `MADV_COLD` em todo processo que não gastou CPU nos últimos 10 min (só manda essas páginas pro
  fim da fila; **20 ms pra 2 GiB, medido**, nada sai da RAM ainda).
- Ao entrar no ocioso: `MADV_PAGEOUT` nos processos da lista `servicos_fundo` (syncthing, steam em bandeja, etc.).
- Nunca no jogo, no launcher dele, no compositor nem no próprio daemon. É o que o Android faz com app em segundo plano.
  [LWN: MADV_COLD e MADV_PAGEOUT](https://lwn.net/Articles/793462/)

**Medido aqui** (`medicoes/pageout.c`, `pageout-teste.sh`): serviço de 2 GiB parado (dados mistos: 20% zerado,
40% estruturas, 20% texto, 20% aleatório) + programa em uso varrendo 512 MiB:

| | lz4 | lzo-rle |
|---|---|---|
| RAM livre antes → depois | 12.820 → 13.967 MB (**+1,15 GB**) | 12.790 → 14.105 MB (**+1,3 GB**) |
| zram: dados → RAM usada | 1.843 → 835 MB | 1.843 → 743 MB |
| tempo do pageout de 2 GiB | 3,7 s | 3,1 s |
| CPU gasta (estimada, descontando o programa em uso) | ~4,3 s | ~3,9 s |
| programa em uso durante o pageout | 10,6 → 10,1 GB/s (−4%, só no segundo do pageout) | sem queda visível |
| serviço acordando e lendo os 2 GiB todos | 1,8 s (era 18–36 ms) | 2,2 s |

Com o zstd do NulaOS a razão fica bem melhor (o item 209 mediu 9,1× contra 3,9× do lz4 em memória real), ao custo de
mais CPU. É um custo de uma vez, pago quando ninguém está usando.

**Risco.** Médio: um serviço que acorda depois paga ~0,9 ms por MB que precisar de volta. Por isso PAGEOUT só nos
serviços da lista e só no ocioso; o resto só ganha COLD, que não custa nada se a RAM nunca apertar.

## 5. ext4 com `commit=60`

**Medido aqui** (`medicoes/writeback.sh`): um log gravando uma linha por segundo, sem fsync, num ext4 de teste:

| `dirty_writeback_centisecs` | `commit` | Escritas no disco por minuto |
|---|---|---|
| 500 (padrão) | 5 (padrão) | 26,1 |
| 1500 | 5 | 24,7 (nada muda) |
| 500 | 60 | **4,2** |
| 1500 | 60 | 4,2 |

Quem acorda o disco no ext4 é o diário (jbd2) a cada `commit` segundos, não o flusher. Menos acordadas deixam o NVMe
ficar nos estados fundos do APST (item 107: ~13 W → ~8 W parado num Dell).
[ext4: commit](https://docs.kernel.org/admin-guide/ext4.html)

**O que fazer.** `commit=60` no fstab da raiz (ou `mount -o remount,commit=60 /`). Btrfs já vem com 30 s.

**Risco.** Médio: numa queda de energia perde até ~60 s de escrita que não pediu fsync (programas que pedem fsync,
como xbps e git, não perdem). Com nobreak, sem problema; sem nobreak, `commit=30` é meio-termo.

## 6. MGLRU com `min_ttl_ms=1000`

**O que fazer.** `echo 1000 > /sys/kernel/mm/lru_gen/min_ttl_ms` no boot (o kernel do Void já vem com MGLRU ligado).

**Ganho.** O kernel não despeja a memória usada no último 1 s; "N=1000 normalmente elimina travadas intoleráveis por
thrashing" (doc do kernel). É a diferença entre o PC ficar 30 s congelado e o earlyoom agir.
[kernel: Multi-Gen LRU](https://docs.kernel.org/admin-guide/mm/multigen_lru.html)

**Risco.** Baixo: se não der pra manter esse 1 s na RAM, o kernel chama o OOM killer mais cedo, que é o mesmo papel do
earlyoom. Não usar 3000+ (mata cedo demais). Não muda nada enquanto a RAM sobra.

## 7. `nula-gamer acordadas`

**O que fazer.** Comando que lê `voluntary_ctxt_switches` + `nonvoluntary_ctxt_switches` de `/proc/*/task/*/status` em
duas amostras e lista quem mais acorda a CPU por segundo (o "powertop" do Nula, sem precisar de perf). Opcional: no eco,
uma vez a cada 10 min, logar quem passou de 50 acordadas/s.

**Medido aqui** (`medicoes/acordadas.rs`, protótipo em Rust só com std, 528 KB): 410 processos, **10–13 ms por
varredura**. Achou na hora os processos de teste e um serviço da VM acordando 99×/s. Uma varredura a cada 10 min custa
0,002% de um núcleo.

**Risco.** Nenhum. É o que mostra qual serviço vale pôr nos itens 4 e 8.

## 8. Folga de timer grande nos serviços de fundo (eco)

**O que fazer.** No eco, o daemon escreve `10000000` (10 ms) em `/proc/PID/timerslack_ns` dos processos da lista
`servicos_fundo` (precisa CAP_SYS_NICE, o daemon tem). No jogo, escreve `0` (volta ao padrão de 50 µs). Filho herda a
folga do pai. Com folga maior o kernel junta os despertares de vários processos num só.
[man proc_pid_timerslack_ns](https://man7.org/linux/man-pages/man5/proc_pid_timerslack_ns.5.html),
[como funciona a folga do hrtimer](https://people.kernel.org/joelfernandes/on-workings-of-hrtimers-slack-time-functionality)

**Medido aqui** (`medicoes/folga.c`, `folga2.sh`): 150 processos acordando em períodos aleatórios de 10–200 ms,
3 repetições: acordadas em 20 s caíram de 50.040 (50 µs) para 49.000 (1 ms, −2%), 45.600 (5 ms, **−9%**) e
36.200 (20 ms, **−28%**). O número de interrupções de timer ficou no ruído da VM (a base variava de 500 a 1.900/s),
então o ganho em energia no PC real é estimado.

**Risco.** Baixo: o serviço fica até 10 ms "atrasado", irrelevante pra syncthing, cron, bluetooth. Nunca aplicar em
áudio (PipeWire), compositor, jogo ou processo de tempo real (o kernel ignora a folga em RT de qualquer jeito).

## 9. Dois agetty em vez de seis

O Void liga agetty nos tty1 a tty6 por padrão. [Void: Services](https://mirrors.lug.mtu.edu/voidlinux/docs/config/services/index.html)

**O que fazer.** No instalador do Nula, deixar só tty1 e tty2 (`rm /var/service/agetty-tty{3..6}` ou `down`).

**Medido aqui:** cada agetty parado = 2,4 MB de RSS, **0,37 MB de PSS**. Quatro a menos ≈ 1,5 MB + 4 runsv.
Pequeno, mas grátis.

## 10. earlyoom → gatilho PSI dentro do nula-gamer

**Medido aqui:** earlyoom 1.7 parado acorda **1 vez por segundo** e usa 0,33 MB de PSS. Um gatilho PSI
(`/proc/pressure/memory`, "some 150000 1000000") no laço do nula-gamer só acorda quando há pressão de verdade:
zero acordadas parado e um processo a menos. [kernel: PSI](https://docs.kernel.org/accounting/psi.html)

**Risco.** Médio: o daemon vira responsável por matar processo. Só vale depois que a `nula-defensivo` estiver pronta;
até lá, manter o earlyoom.

## 11. Áudio: `power_save` 10 no eco, 0 no jogo

O kernel do Void vem com `SND_HDA_POWER_SAVE_DEFAULT=1`: o codec da placa-mãe desliga depois de **1 s** de silêncio.
No jogo isso pode dar estalo e cortar o começo de um som curto depois de silêncio.

**O que fazer.** `/sys/module/snd_hda_intel/parameters/power_save` = `10` no eco e `0` no jogo (o daemon já volta tudo
ao sair). [Arch Wiki: Power management (áudio)](https://wiki.archlinux.org/title/Power_management#Audio)

**Ganho.** Não piora o jogo; no eco quase o mesmo que 1 s. Estimado.

---

## Testado e não recomendado

- **DAMON_RECLAIM ligado o tempo todo.** Medido com a interface sysfs do DAMON (`medicoes/damon-*.sh`), mesmos
  parâmetros do DAMON_RECLAIM: o kdamond gastou **1,35 s de CPU em 80 s (~1,7% de um núcleo) o tempo todo** e, com a
  RAM quase toda livre, só conseguiu mandar ~2 MB/s pro zram (tentou 2,5 GB, aplicou 38 MB). Com a cota de 10 ms
  ficou preso na cota 29 de 31 vezes. O item 4 faz o mesmo serviço direcionado e com custo de uma vez só. Se um dia
  usar, só com as marcas d'água ligadas (fica parado com a RAM sobrando).
  [kernel: DAMON-based Reclamation](https://kernel.org/doc/html/latest/admin-guide/mm/damon/reclaim.html)
- **`vm.dirty_writeback_centisecs` 1500 sozinho:** medido, 26,1 → 24,7 escritas/min, dentro do ruído (ver item 5).
- **KSM:** só junta memória marcada com `MADV_MERGEABLE` (VMs). Desktop e Wine não marcam; o ksmd só ia gastar CPU.
- **`vm.stat_interval`:** os workers de vmstat já param sozinhos em núcleo ocioso desde que o tick ficou sob demanda;
  não espero ganho mensurável. Estimado.

---

## Ajustes pro nula-gamer aplicar sozinho

**No eco (e voltar no jogo, com o diário que já existe):**

| Caminho | Eco | Jogo |
|---|---|---|
| `/proc/PID/timerslack_ns` (só `servicos_fundo`) | `10000000` | `0` |
| `/sys/module/snd_hda_intel/parameters/power_save` | `10` | `0` |
| `process_madvise(MADV_COLD)` em processo sem CPU há 10 min, a cada 10 min | sim | não |
| aviso de MCLK preso: `pp_dpm_mclk` no topo + `gpu_busy_percent` < 5 por 60 s | só lê | não |

**No ocioso (novo, via swayidle; volta pro eco no resume):**

| Caminho | Valor |
|---|---|
| `/sys/devices/system/cpu/cpufreq/policy*/energy_performance_preference` | `power` |
| boost da CPU (o mesmo que `cpu_boost_eco`) | desligado |
| `process_madvise(MADV_PAGEOUT)` nos `servicos_fundo` | uma vez ao entrar |
| `/sys/class/drm/cardN/device/power_dpm_force_performance_level` | `low` (opt-in) |

**Fixo (boot/instalador, não alterna):**

| Caminho | Valor |
|---|---|
| `/sys/kernel/mm/lru_gen/min_ttl_ms` | `1000` |
| fstab da raiz ext4 | `commit=60` (ou 30 sem nobreak) |
| `/var/service/agetty-tty3..6` | desligados |
| niri `output` | `modeline` CVT-RB se o `checar` mandar |

**Só diagnóstico no `nula-gamer checar`:** blanking do modo atual (< 450 µs = MCLK preso, com modeline pronto) e % de
tempo no C-state mais fundo (perto de 0% = C6 desligado na BIOS).

Sugestão de config nova em `/etc/nula-gamer.conf`:

    servicos_fundo =            # processos que ganham folga de timer no eco e vão pro zram no ocioso
    folga_timer_eco = 10        # ms
    ram_fria_eco = sim          # MADV_COLD em processo parado há 10 min
    ocioso_epp = power
    ocioso_boost = nao
    ocioso_gpu_nivel =          # vazio = não mexe; low = força clock mínimo (pode piscar)
    audio_power_save_eco = 10
    audio_power_save_jogo = 0

## O que só dá pra conferir no PC do Dani

1. `cat /sys/class/drm/card*/device/pp_dpm_mclk` parado com o monitor na taxa máxima: se o `*` estiver no 2000 MHz, o
   item 1 vale ~20 W. Conferir também com wattímetro ou `power1_average` do hwmon.
2. `cpupower idle-info` / `turbostat`: tempo em C2 (CC6) parado.
3. Item 4 com o zstd do Nula e serviços reais (quanto cada um libera e quanto demora pra acordar).
4. Se o monitor aceita o modeline CVT-RB pelo cabo usado (DP sim; HDMI 2.0 tem limite de 600 MHz).
