# NulaOS: 15 diferenciais que (quase) ninguém tem

Pesquisado em 12/12/2026. Complementa o `nula-diferenciais/DIFERENCIAIS.md` (pausa que devolve a RAM,
update que não pode piorar, dedo-duro do engasgo, recibo de custo, selo prova, fundo que dorme,
"por que isso está aqui?"): **nada daqui repete aqueles 7 nem os 505 itens do `RUST-MELHORIAS.md`**.
Onde encosta em algum, está dito.

Como ranqueei: **nota = utilidade (1–5) × originalidade (1–5) ÷ trabalho** (P = 1, M = 2, G = 3;
meio-termo vira 1,5 ou 2,5). Utilidade pensando num estudante que joga e programa num PC
tipo Ryzen 5 4600G + RX 580.

Legenda da pesquisa: **ninguém faz** · **existe só em X, mas não integrado** · **já existe** (esses foram pro fim).

| # | Ideia | U | O | Trab. | Nota |
|---|---|---|---|---|---|
| 1 | Termômetro da pasta térmica e da poeira | 4 | 5 | P | 20 |
| 2 | O PC que testa sozinho (A/B automático de ajustes) | 4 | 5 | M | 10 |
| 3 | "Chill" + estabilizador de FPS automático | 4 | 4 | M | 8 |
| 4 | Conta de luz por jogo, em reais | 3 | 4 | P/M | 8 |
| 5 | Undervolt automático da RX 580 com recuo por travamento | 4 | 4 | M/G | 6,4 |
| 6 | Receitas de jogo medidas no teu hardware (no Acervo) | 4 | 4 | M/G | 6,4 |
| 7 | "Quem mexeu?" — histórico de quem mudou cada ajuste do kernel | 3 | 4 | M | 6 |
| 8 | Saves que atravessam o dual boot sozinhos | 3 | 4 | M | 6 |
| 9 | Veredito do gargalo em português | 4 | 3 | M | 6 |
| 10 | Nada se perde na queda de luz | 4 | 3 | M | 6 |
| 11 | Latência de entrada medida pelo próprio compositor | 3 | 4 | M/G | 4,8 |
| 12 | Galho do sistema (branch tipo git pro SO inteiro) | 3 | 3 | M | 4,5 |
| 13 | Prefetch por jogo (o Prefetch do Windows, só que pra jogo) | 3 | 3 | M | 4,5 |
| 14 | Rede que prioriza o jogo sozinha | 3 | 3 | M | 4,5 |
| 15 | Cache binário por consenso no Acervo | 3 | 3 | G | 3 |

---

## 1. Termômetro da pasta térmica e da poeira — nota 20

**O que é:** o Nula acompanha por meses quantos °C o processador e a placa esquentam **por watt** consumido.
Quando essa conta piora (pasta secando, dissipador entupido de poeira, ventoinha gastando), avisa: "tá na hora de limpar / trocar a pasta".

**Quem chega perto:** **ninguém faz.** Todo monitor (HWiNFO, LACT, CoolerControl, sensors) mostra a temperatura
de agora; nenhum que achei calcula a tendência de °C/W ao longo do tempo. Os guias de "quando trocar a pasta"
mandam olhar se a temperatura "parece mais alta", a olho (Engadget, ctrl.blog).

**Como faria:** daemon minúsculo em Rust (pode morar no nula-gamer) lendo hwmon a cada 30 s só quando a carga
está estável: temperatura (`k10temp` Tctl e `amdgpu` temp1), potência (`amdgpu` power1_average; CPU pelo
powercap/RAPL se o 4600G expuser — conferir `ls /sys/class/powercap` no PC) e ventoinha (`fan1_input`, `pwm1`).
Por dia, ajusta uma reta `T = T_ambiente + R·P`: a **inclinação R (°C/W)** não depende do calor do quarto, porque o
ambiente vai pro intercepto. Guarda R por dia; se a média do mês subir 15% contra os 3 primeiros meses, avisa.
Bônus: mesma rotação de ventoinha com PWM maior = rolamento gastando; mesmo PWM com mais °C = poeira.
Num lugar quente e com poeira, isso paga sozinho. Mostra um gráfico no modo ASCII.

**Trabalho:** P (uns dias). O difícil é só esperar meses pra ver a curva.

---

## 2. O PC que testa sozinho (A/B automático de ajustes) — nota 10

**O que é:** você joga normal e o Nula, sem você perceber, alterna entre duas configurações a cada sessão
(ex.: `scx_lavd` × escalonador padrão, NTSYNC ligado × desligado, `mesa-radv-nula` × Mesa normal).
Depois de umas 10 sessões de cada, diz: "no CS2, o lavd deu +6% no 1% low, com 95% de certeza. Deixo ligado?".

**Quem chega perto:** **ninguém faz.** O CachyOS deixa trocar de escalonador na mão; benchmarks (Phoronix,
FOSDEM 2025 sobre sched_ext) testam fora da tua máquina. Achei um post de blog só *propondo* trocar de
escalonador durante o jogo olhando o FPS, sem nada implementado. É o "tudo prova" levado ao extremo:
os 505 itens do RUST-MELHORIAS viram testes de verdade no teu uso, não chute.

**Como faria:** o nula-gamer já sabe quando o jogo abre e fecha e já troca o escalonador. Falta:
sortear o braço (A ou B) em cada abertura, ligar o log do MangoHud, e um `nula-experimento` que junta
1% low, p99 do tempo de quadro e watts por sessão. Teste estatístico sequencial (Mann-Whitney ou
bootstrap), parando quando tiver certeza ou em 15 sessões. Honestidade embutida: sessão de jogo varia
muito (mapa, cena), então o relatório mostra a margem de erro e diz "empate" quando for empate.

**Trabalho:** M (1–2 semanas). Liga com o item 6.

---

## 3. "Chill" + estabilizador de FPS automático — nota 8

**O que é:** o FPS limite muda sozinho: cai quando você não está mexendo (menu, AFK, cutscene) e volta ao
máximo no primeiro movimento do mouse; e, jogando, o teto fica perto do que a placa sustenta sempre,
pra o tempo de quadro ficar liso em vez de 90-60-90. É o "gamer e leve ao mesmo tempo, sem comando" dentro do próprio jogo.

**Quem chega perto:** **existe só no Windows (Radeon Chill da AMD), mas não no Linux.** O Chill baixa o FPS
conforme a entrada e economiza energia; no Linux não achei nada. O MangoHud e o gamescope têm limite de FPS, mas fixo
ou trocado na mão por atalho.

**Como faria:** o `nula-atalhos` já lê o evdev; dá pra saber o instante da última entrada sem custo.
O limite muda em tempo real pelo socket de controle do MangoHud (`control=`) — conferir se ele aceita
trocar o valor; se não, um layer Vulkan mínimo próprio de limitador. Regra de estabilizador: teto = percentil 5
do FPS dos últimos 30 s, sobe 5 FPS por vez quando sobra GPU. Lista de jogos competitivos onde o Chill
fica desligado (latência importa mais).

**Trabalho:** M.

---

## 4. Conta de luz por jogo, em reais — nota 8

**O que é:** "Este mês o Cyberpunk gastou 14 kWh = R$ 13,80; o navegador parado de madrugada, R$ 2,10."
Com a tarifa da tua conta (e a bandeira do mês) configurada.

**Quem chega perto:** **existe só pra servidor, mas não pra desktop nem em dinheiro.** O Scaphandre (em Rust)
divide a energia RAPL por processo pra datacenter/Kubernetes; existem calculadoras de conta que você preenche
na mão. Nenhum sistema mostra R$ por app.

**Como faria:** energia da GPU pelo hwmon do amdgpu, da CPU pelo RAPL (ou estimada por tempo de CPU se o
4600G não expuser), divididas por processo como o Scaphandre faz (proporcional ao tempo de CPU / à app em
primeiro plano pra GPU). Soma por cgroup do jogo (o nula-gamer já identifica). Mostra no modo ASCII e no fim
da sessão. É também a melhor propaganda do modo eco: "o modo eco te economizou R$ 6 este mês".
Exemplo de conta: jogo a 200 W, 3 h por dia, 30 dias = 18 kWh.

**Trabalho:** P/M.

---

## 5. Undervolt automático da RX 580 com recuo por travamento — nota 6,4

**O que é:** um comando que acha sozinho a menor voltagem estável da tua placa, testando passo a passo,
e se o PC travar no meio, volta pro último valor bom no próximo boot.

**Quem chega perto:** **existe só pra NVIDIA no Linux e pra AMD só no Windows.** O PenguinBurner (2026) faz
auto-undervolt no Linux, mas só NVIDIA. O Adrenalin tem "Undervolt GPU" automático, mas a própria AMD diz que
é só em algumas placas, e o ajuste automático de sistema é RX 5000+. Pra Polaris no Linux, só LACT e tutorial (manual) —
o item 7 da lista de melhorias.

**Como faria:** com `amdgpu.ppfeaturemask=0xffffffff`, escrever em `pp_od_clk_voltage` descendo 10 mV
nos estados altos. Teste de 10 min por passo com um shader de computação que confere o resultado
(pega erro silencioso, não só travamento) + vigiar reset do amdgpu no dmesg. Antes de cada passo grava
"testando X mV" em disco; se o boot seguinte achar essa marca, sabe que travou e volta. No fim, +25 mV de margem.
Aplicar só depois do login (boot sempre na voltagem de fábrica). Undervolt não estraga peça; o pior caso é travar e perder o que estava aberto — avisar isso.

**Trabalho:** M/G.

---

## 6. Receitas de jogo medidas no teu hardware — nota 6,4

**O que é:** no Acervo, além de pacotes, "receitas" por jogo (versão do Proton, variáveis, gamescope/FSR,
camadas do nula-turbo) **com o resultado medido** por classe de hardware: "RX 580 8 GB + Zen 2: 1% low +12%".
O `nula-turbo --auto` aplica a melhor pro teu PC.

**Quem chega perto:** **existe em partes, ninguém com números.** O ProtonDB tem relatos com GPU, mas é nota e
texto, sem FPS medido, e você digita as opções na mão. Os instaladores do Lutris aplicam scripts, sem medição.

**Como faria:** formato TOML em `acervo/receitas/<appid>.toml`, revisado como os templates (mesmo lint, sem
comando arbitrário: só chaves conhecidas). Os números vêm do item 2, enviados só se a pessoa topar, anônimos
(modelo de GPU/CPU, driver, métrica). Precisa de gente usando pra ter dado; começa com as medições do próprio Dani.

**Trabalho:** M/G.

---

## 7. "Quem mexeu?" — histórico de quem mudou cada ajuste do kernel — nota 6

**O que é:** `nula quem-mexeu cpufreq` responde: "às 21:04 o `tlp` mudou o EPP de performance pra power;
às 21:04:02 o nula-gamer voltou; eles estão brigando". Vale pra qualquer sysctl e arquivo do /sys.

**Quem chega perto:** **existe só como auditoria genérica, mas não integrado.** Dá pra montar com auditd ou
systemtap (a Red Hat tem um artigo só pra isso), e ferramentas de segurança alertam escrita em sysctl.
Mas usuário comum sofre: no fórum do Manjaro, alguém levou um tempão pra descobrir que o daemon do
Tuxedo Control Center resetava o governor. Briga entre gamemode, TLP e power-profiles-daemon é clássica.

**Como faria:** programa eBPF com aya num kprobe da escrita do sysfs (`kernfs_fop_write_iter`) e do sysctl,
filtrando caminhos de interesse; guarda hora, processo, pai, caminho e valor novo num anel. Detector de
briga: mesmo arquivo alternado por 2 programas em poucos minutos = aviso. Junta com o diário que o nula-gamer
já grava em `/run/nula-gamer/originais`.

**Trabalho:** M.

---

## 8. Saves que atravessam o dual boot sozinhos — nota 6

**O que é:** jogou no Windows, trocou pro NulaOS com o `nula-troca`: o save já está lá, no lugar certo dentro do
prefixo do Wine. E o contrário. Pra jogos fora da nuvem da Steam e emuladores.

**Quem chega perto:** **existe só manual.** O Ludusavi (Rust) faz backup nos dois sistemas, mas o próprio autor
diz que sincronizar entre SOs "é muito difícil" e que dá pra fazer com redirecionamentos, de forma "bem chata".

**Como faria:** usar o Ludusavi como biblioteca (já sabe onde cada jogo salva nos dois SOs, pelo manifesto do
PCGamingWiki). O `nula-troca` roda dos dois lados: antes de hibernar, exporta os saves pra uma partição
pequena compartilhada (exFAT), porque a partição do Windows pode ter BitLocker e não dá pra mexer em NTFS
hibernado. Do outro lado, importa. Conflito: fica o mais novo, e o outro vai pra um ponto do `volta`.

**Trabalho:** M. Depende do nula-troca sair do esboço.

---

## 9. Veredito do gargalo em português — nota 6

**O que é:** um canto do overlay diz o que está segurando o FPS **e o que fazer**: "preso na GPU → usa FSR ou baixa
sombras"; "preso numa thread da CPU → pode subir gráficos de graça"; "VRAM cheia → baixa texturas";
"compilando shader → só na primeira vez".

**Quem chega perto:** **existe só no Windows (e sem conselho).** O PresentMon da Intel tem a métrica "GPU Busy" pra
ver se é CPU ou GPU, mas mostra número, não conselho. O MangoHud mostra carga, sem veredito. O CapFrameX está
chegando ao Linux em 2026, mas é análise de benchmark. Diferente do "dedo-duro" (que culpa programa de fundo): aqui é o próprio jogo.

**Como faria:** `gpu_busy_percent` do amdgpu, tempo de CPU por thread do jogo (`/proc/<pid>/task`), VRAM e GTT
por processo pelo fdinfo do DRM (GTT subindo com VRAM cheia = transbordou), picos coincidindo com compilação
de shader. Regras simples, texto em português, saída no MangoHud (`custom_text`/arquivo) e no modo ASCII.

**Trabalho:** M.

---

## 10. Nada se perde na queda de luz — nota 6

**O que é:** a luz caiu (no Brasil isso acontece). Quando o PC volta, o Nula diz "desligou do nada às 14:32"
e oferece: teus projetos como estavam 5 min antes, as janelas do niri nos mesmos lugares, os terminais
nas mesmas pastas.

**Quem chega perto:** **existe em pedaços, mas não integrado.** Snapper/Timeshift tiram snapshot de hora em hora,
pensando em sistema. O protocolo de sessão do Wayland (wayland-protocols 1.48, abril 2026) só agora começa a
ser implementado por KDE e GNOME, e depende de cada app. Ninguém junta "projeto + janelas + terminais" pra queda de luz.

**Como faria:** snapshot btrfs de `~/projetos` a cada 5 min **só se algo mudou** (custa quase nada), guarda 24 h.
A cada minuto salva `niri msg -j windows` e a pasta/comando de cada shell (via `/proc`). Marca de
desligamento limpo no runit; sem ela no boot, mostra a tela de recuperação. CRIU pros terminais é opcional (aí vira G).

**Trabalho:** M.

---

## 11. Latência de entrada medida pelo próprio compositor — nota 4,8

**O que é:** o overlay mostra "clique → tela: 23 ms" sem câmera nem Arduino. Dá pra comparar VRR, vsync,
mailbox e gamescope com número, não com "parece mais leve".

**Quem chega perto:** **ninguém entrega pro usuário.** Hoje mede-se com hardware (câmera no latencytool, Arduino,
o analisador do Reflex da NVIDIA) ou com experimento de desenvolvedor (um blog de julho/2026 com `VK_EXT_present_timing`
e entrada sintética). Nenhum compositor mostra isso.

**Como faria:** patch no niri: o libinput dá a hora de cada evento; o compositor sabe quando o cliente em foco
manda o próximo quadro depois disso e quando a tela trocou (feedback de apresentação). Isso é um piso da
latência (o jogo pode só reagir no quadro seguinte); dizer isso na tela. Combina com o item 2 pra testar opções.

**Trabalho:** M/G (patch num compositor de terceiros).

---

## 12. Galho do sistema — nota 4,5

**O que é:** `nula galho novo teste` cria uma cópia do sistema (snapshot btrfs), você entra nela, instala e quebra o que
quiser; depois `juntar` (repete só as instalações no sistema de verdade) ou `jogar fora`. Git branch pro SO.

**Quem chega perto:** **existe em partes.** O `transactional-update shell` do openSUSE mexe num snapshot novo, mas
só vale depois de reiniciar e não "junta" de volta; o `rpm-ostree usroverlay` é temporário; distrobox é contêiner de outra distro.

**Como faria:** snapshot do subvolume raiz, entrar com namespaces (unshare/bubblewrap + chroot, socket do Wayland
passado pra apps gráficas), gravar as transações do `xbps-install`/`acervo` feitas lá dentro. `juntar` = `volta`
tira ponto e repete a lista no sistema real. Bom pra estudar e testar toolchain sem medo.

**Trabalho:** M.

---

## 13. Prefetch por jogo — nota 4,5

**O que é:** o Nula grava quais pedaços de arquivo cada jogo lê nos primeiros 60 s; na próxima vez, assim que o jogo
abre, já manda o disco ler tudo em paralelo, na ordem certa.

**Quem chega perto:** **existe no Windows (Prefetch, desde o XP) e no boot do ChromeOS/Android, mas não pra jogo no Linux.**
Uma palestra da LPC 2025 mostra gravar e repetir leitura pro boot do Android. No Linux desktop, o `preload` e o
`ureadahead` morreram.

**Como faria:** gravar com fanotify ou eBPF (arquivo + trecho), guardar por jogo; repetir com io_uring +
`posix_fadvise(WILLNEED)` assim que o proc connector do nula-gamer vê o exec (ele já reage em 17 ms).
Honestidade: no NVMe o ganho pode ser quase nada; em SSD SATA e HD é onde aparece. Medir antes de prometer.

**Trabalho:** M.

---

## 14. Rede que prioriza o jogo sozinha — nota 4,5

**O que é:** abriu jogo online, os pacotes dele passam na frente; download da Steam, torrent, backup e update
ficam em "baixa prioridade" até você fechar o jogo. Sem configurar nada.

**Quem chega perto:** **existe só no Windows com placa Killer (e em roteador gamer).** No Linux há eltrafico e
TrafficToll, que limitam banda por app, mas na mão. O item 243 da lista (CAKE) é a peça; falta a parte automática.

**Como faria:** o nula-gamer já põe o jogo num cgroup; nftables marca DSCP pelo cgroup (`socket cgroupv2`):
jogo = EF, o resto conhecido = CS1. CAKE em diffserv4 na saída, com a banda um pouco abaixo do teu upload. Desliga no modo eco.

**Trabalho:** M.

---

## 15. Cache binário por consenso no Acervo — nota 3

**O que é:** quem compila um pacote do Acervo publica o hash assinado do resultado. Quando 3 pessoas independentes
chegam no mesmo hash, os outros podem baixar o binário em vez de compilar; e se o teu build der diferente, alarme.

**Quem chega perto:** **existe só pra repositório oficial, e experimental.** O rebuilderd confere builds do Arch/Debian;
o `repro-threshold` (experimental, só apt por enquanto) exige N reconstrutores concordando. O Chaotic-AUR dá binário,
mas centralizado. Pra repositório de usuário, por consenso, não achei.

**Como faria:** builds reproduzíveis no xbps-src (SOURCE_DATE_EPOCH etc.), assinatura com Sequoia/minisign, um índice
simples no git do Acervo. Grande porque reprodutibilidade dá muito trabalho pacote a pacote.

**Trabalho:** G.

---

## Já existe (descartei como "inédito")

- **Proteger o terminal de comando colado perigoso** (curl | sh, caractere disfarçado): o `tirith` (Rust) já faz.
- **Auto-undervolt no Linux**: existe pra NVIDIA (PenguinBurner). Pra AMD/Polaris continua sendo o item 5.
- **Energia por processo**: Scaphandre e Kepler fazem pra servidor; o diferencial é só o item 4 (desktop, em R$).
- **Limite de banda por app no Linux**: eltrafico, TrafficToll, Little Snitch chegou ao Linux em 2026 (firewall). Automático por modo jogo é o item 14.
- **Snapshot periódico**: snapper timeline e Timeshift. O diferencial é o item 10 (queda de luz + janelas + terminais).

## Ordem que eu faria

1. **Termômetro da pasta** (P, quase só ler sysfs) e **conta de luz** (P/M): baratos, chamam atenção, mostram números.
2. **A/B automático** (M): transforma tudo que já foi feito (nula-gamer, lavd, NTSYNC, mesa-radv-nula) em prova.
3. **Chill + estabilizador** (M): responde direto ao "gamer e leve ao mesmo tempo sem comando".
4. **Quem mexeu?** junto com o dedo-duro do engasgo: mesmo eBPF/aya.

## Fontes

- Radeon Chill (AMD): https://www.amd.com/en/products/software/adrenalin/radeon-software-chill.html
- Ideia (não implementada) de trocar escalonador durante o jogo: https://revwhiteshadow.gitlab.io/blog/idea-using-bpf-to-dynamically-switch-cpu-schedulers-for-better-game-fps
- FOSDEM 2025, sched_ext e FPS: https://fosdem.org/2025/events/attachments/fosdem-2025-4618-level-up-your-linux-gaming-how-schedext-can-save-your-fps/slides/237450/Level_up_nKtb5A3.pdf
- Quando trocar pasta térmica (Engadget): https://engadget.com/2335099/why-its-important-to-change-pc-thermal-paste/
- Intel sobre trocar pasta (ctrl.blog): https://www.ctrl.blog/entry/repaste-thermal-compound/
- Scaphandre, energia por processo: https://hubblo-org.github.io/scaphandre/book/explanations/how-scaph-computes-per-process-power-consumption.html
- PenguinBurner (auto-undervolt NVIDIA no Linux): https://pypi.org/project/penguin-burner/0.1.2/
- AMD, ajustes automáticos do Adrenalin: https://amd.com/en/resources/support-articles/faqs/DH3-020.html
- Undervolt manual da RX 4xx/5xx no Linux: https://linuxreviews.org/HOWTO_undervolt_the_AMD_RX_4XX_and_RX_5XX_GPUs
- ProtonDB, o que os relatos têm: https://webiano.digital/knowledge-base/operating-systems/os-compatibility/protondb/
- Red Hat, quem escreve em /sys ou /proc: https://access.redhat.com/solutions/6865981
- Manjaro, o que muda meu governor: https://forum.manjaro.org/t/what-is-changing-my-cpupower-governor/80598
- Ludusavi, dual boot é manual: https://github.com/mtkennerly/ludusavi/discussions/270
- Intel PresentMon (GPU Busy): https://game.intel.com/intel-presentmon/
- MangoHud (limite de FPS, socket de controle): https://raw.githubusercontent.com/flightlessmango/MangoHud/master/README.md
- CapFrameX vindo pro Linux: https://overclock3d.net/news/software/linux-benchmarking-transformed-capframex-is-coming-to-linux/
- wayland-protocols 1.48 com gestão de sessão: https://phoronix.com/news/Wayland-Protocols-1.48
- Medir latência com VK_EXT_present_timing (2026): https://themaister.net/blog/2026/07/
- latencytool (com câmera): https://github.com/mstoeckl/latencytool
- transactional-update (openSUSE): https://github.com/openSUSE/transactional-update
- Prefetcher do Windows: https://www.Wikipedia.com/wiki/Prefetcher
- LPC 2025, prefetch gravar e repetir no boot: https://lpc.events/event/19/contributions/2154/contribution.pdf
- Intel Killer, prioridade por app: https://intel.com/content/www/us/en/support/articles/000059083.html
- eltrafico (limite por app no Linux): https://github.com/sigmasd/eltrafico
- TrafficToll: https://pypi.org/project/traffictoll/
- rebuilderd: https://github.com/kpcyrd/rebuilderd
- repro-threshold: https://docs.rs/crate/repro-threshold/0.1.0/source/README.md
- tirith: https://github.com/sheeki03/tirith
- Little Snitch no Linux (heise): https://heise.de/-11250914
