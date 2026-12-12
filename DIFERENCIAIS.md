# Diferenciais do NulaOS

Coisas úteis que nenhum sistema entrega pronto hoje (pesquisado em 12/12/2026). Cada uma diz o que é, por que ajuda, quem chegou perto e como fazer no Nula.

Identidade que amarra tudo: **"nada sobra, tudo prova"**. Cada diferencial abaixo mede alguma coisa e mostra o número pro usuário.

**★ = os 3 que eu faria primeiro.**

---

## ★ 1. Pausa que devolve a RAM (Quick Resume de PC)

**O que é:** um atalho pausa o jogo (ou qualquer app) e devolve a RAM dele pro sistema. Você abre outra coisa pesada, e quando volta o jogo continua do mesmo quadro em poucos segundos.

**Por que é útil:** num PC de 8 ou 16 GB, dá pra largar um jogo aberto, abrir o navegador, o Blender ou outro jogo, e voltar sem fechar nem perder o save. É o "gamer e leve ao mesmo tempo" levado ao pé da letra.

**Quem chegou perto:**
- Xbox Series tem Quick Resume, mas só em console.
- [Nyrna](https://GitHub.com/Merrit/nyrna) pausa jogos no Linux X11 e no Windows, mas a própria página diz que **não libera RAM** e não faz suspender pra disco.
- [FrostByte](https://vladislavtsytrikov.github.io/frostbyte/) congela apps de fundo com SIGSTOP no GNOME, sem devolver memória.
- O CRIU já salva apps com GPU ([LWN](https://lwn.net/Articles/1024747), [CRIUgpu](https://arxiv.org/html/2502.16631v1)), mas é voltado pra servidor e IA, não pra jogo.

**Como fazer no Nula (esforço médio, 1–2 semanas):**
- Rodar cada jogo no seu próprio cgroup (o nula-gamer já sabe quando um jogo abre).
- Pausar = `cgroup.freeze = 1` e depois `memory.reclaim` com o tamanho da RAM dele. As páginas vão pro zram/zswap, comprimidas.
- Voltar = `cgroup.freeze = 0`. As páginas voltam sob demanda.
- Atalho no niri + um botão no modo ASCII. Mostrar "liberou 3,4 GB" ao pausar.
- Cuidado: jogo online cai por tempo esgotado. Manter uma lista de jogos só offline, e avisar nos outros. A VRAM da GPU não é liberada nessa primeira versão.

---

## ★ 2. Atualização que não pode piorar

**O que é:** depois de cada atualização, o Nula mede sozinho o tempo de boot, a RAM parada e uns testes rápidos. Se piorou além de um limite (ex.: +5% de RAM ou +10% de boot), ele volta pro ponto anterior com o `volta` e conta o que aconteceu.

**Por que é útil:** quem usa Linux já passou por uma atualização que deixou tudo mais lento sem aviso. Aqui o "nada sobra" vira garantia, não promessa.

**Quem chegou perto:**
- Fedora bootc/CoreOS com greenboot volta sozinho quando o boot **falha** ([docs](https://docs.fedoraproject.org/bg/bootc/auto-updates/)). Android A/B e ChromeOS fazem o mesmo. Nenhum volta por **desempenho**.
- Windows só deixa desinstalar update na mão quando fica lento.
- Clear Linux media desempenho na fábrica, não na máquina do usuário (e foi descontinuado).

**Como fazer no Nula (esforço médio, depende do nula-bench):**
- `volta` já tira snapshot antes de instalar. Falta o passo depois.
- Serviço `nula-guarda` roda no primeiro boot pós-update: mede boot (tempo do runit até o login), RAM parada 60 s depois do login, e 3 microtestes do nula-bench.
- Compara com a média das últimas 5 medições. Se passou do limite, marca o snapshot anterior pro próximo boot e mostra o motivo ("o pacote X subiu a RAM parada em 40 MB").
- Opção de "manter mesmo assim" pra não brigar com o usuário.

---

## ★ 3. Dedo-duro do engasgo

**O que é:** quando o jogo engasga, o Nula anota **quem causou**: "às 21:03 o jogo travou 48 ms; o culpado foi o indexador de arquivos usando o disco". Mostra na hora num canto da tela e guarda um histórico.

**Por que é útil:** hoje você vê o pico no gráfico do MangoHud, mas não sabe de quem é a culpa. Saber o culpado resolve o problema de vez.

**Quem chegou perto:**
- [Stuttometer](https://forums.blurbusters.com/viewtopic.php?p=129172) faz algo parecido, mas só no Windows, e aponta mais pra drivers do que pra outros programas.
- PresentMon, Nsight e PIX são ferramentas de desenvolvedor de jogo, não do dia a dia.
- No Linux não achei nada que ligue o pico de quadro a um processo de fundo.

**Como fazer no Nula (esforço médio a alto):**
- MangoHud já grava o tempo de cada quadro; ler esse log ao vivo.
- Programa eBPF em Rust (aya) olhando `sched_switch` (quem tirou a CPU do jogo), I/O de bloco e pressão de memória (PSI).
- Quando um quadro passa de 2× a mediana, juntar os 200 ms em volta e eleger o processo mais culpado.
- Notificação curta + `nula engasgos` lista o histórico. Se o mesmo culpado aparecer 3 vezes, sugerir pausar ele no modo jogo.

---

## 4. Recibo de custo antes de instalar

**O que é:** antes de instalar um pacote, o `xbps-install` e o `acervo` mostram quanto ele custa de verdade: RAM parado, disco, segundos a mais no boot e quantas vezes por segundo ele acorda a CPU.

**Por que é útil:** todo gerenciador mostra só o tamanho em disco. O que pesa no PC é RAM e CPU de fundo.

**Quem chegou perto:** ninguém mostra RAM. Usuários pedem isso há anos ([YunoHost](https://forum.yunohost.org/t/feature-request-show-how-much-resources-aprox-uses-an-app/25936), [Haiku](https://discuss.haiku-os.org/t/package-management-gui-or-not-show-compare-warn-in-case-required-available-bfs-allocation-size/15454)). Android só mostra tamanho.

**Como fazer no Nula (esforço médio):** o CI do Acervo (que já tem `verificar.yml`) sobe o pacote numa VM leve, abre, espera 30 s e mede. Grava o recibo junto do pacote no repositório. Pacote sem medição aparece como "sem recibo".

---

## 5. Selo "prova" em cada peça

**O que é:** `nula prova gzip` mostra a medição daquela ferramenta em Rust contra a versão em C: velocidade, RAM, tamanho, e quantos testes de saída idêntica passaram.

**Por que é útil:** é a identidade do Nula em um comando. Ninguém precisa acreditar, é só olhar.

**Quem chegou perto:** Phoronix mede distros de fora; Clear Linux media dentro da Intel. Nenhuma distro entrega a prova junto do pacote.

**Como fazer no Nula (esforço baixo):** as medições já existem em `nula-base-rust/*/medicoes/`. Padronizar num arquivo `prova.toml` dentro de cada `.xbps` e escrever o comando que lê e mostra.

---

## 6. Fundo que dorme sozinho

**O que é:** apps que você não está usando dormem depois de alguns segundos e acordam quando você clica na janela. Durante um jogo, tudo dorme, menos o que toca som ou está em chamada.

**Por que é útil:** é o jeito de ser leve e gamer sem comando nenhum.

**Quem chegou perto:** macOS App Nap e Windows EcoQoS (diminuem prioridade, não congelam). [napd](https://github.com/Toxblh/napd) faz isso no Wayland/niri, mas só baixa prioridade e é bem novo (2 estrelas, 1 commit). FrostByte congela, mas só no GNOME.

**Como fazer no Nula (esforço baixo a médio):** juntar com o nula-gamer (que já pausa serviços listados). Foco de janela pelo protocolo do niri, PipeWire pra saber quem toca som, e a mesma pausa do item 1, sem o reclaim no começo. Lista de exceções editável.

---

## 7. "Por que isso está aqui?" em português

**O que é:** `nula porque <processo|porta|arquivo>` responde em português de onde veio, quem iniciou, de qual pacote é e quanto está custando agora.

**Quem chegou perto:** [witr](https://www.tecmint.com/witr-why-process-is-running-linux/) faz a parte de "quem iniciou" e já está no Debian. Então não é inédito sozinho. O diferencial é juntar com o custo e com a sugestão ("isso nunca foi usado em 30 dias, quer remover?").

**Como fazer no Nula (esforço baixo):** reescrever em Rust só o que o Void usa (runit em vez de systemd) e somar `xbps-query -o` e a RAM do cgroup.

---

## Ideias que já existem (descartadas como "inédito")

- **Marca de origem de arquivo baixado** (o "Mark of the Web" do Windows): o [linprov](https://docs.rs/crate/linprov/0.3.0/source/README.md) já faz no Linux com eBPF. Dá pra empacotar, mas não é diferencial.
- **Modo jogo automático:** Windows tem Game Mode, Feral tem gamemode. O nula-gamer já cobre.
- **Voltar atrás depois de quebrar:** NixOS, Silverblue e snapper já fazem. O diferencial é o item 2 (voltar por desempenho).

## Ordem sugerida

1. Pausa que devolve a RAM (item 1), junto com o fundo que dorme (item 6), porque usam o mesmo código.
2. Atualização que não pode piorar (item 2), assim que o nula-bench estiver pronto.
3. Dedo-duro do engasgo (item 3), o mais trabalhoso e o mais chamativo.

Em paralelo, o selo "prova" (item 5) é barato e usa medições que já existem.
