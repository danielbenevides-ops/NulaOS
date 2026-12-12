# Warzone a 70 FPS em 1440p (Ryzen 5 4600G + RX 580)

Meta: **70 FPS no mínimo, com o jogo saindo em 1440p** no teu monitor.

## A resposta curta

- **70 FPS desenhados em 1440p nativo na RX 580 não fecha.** Uma RTX 3060 Ti, bem mais forte, fez 70 de média em 1440p nativo no preset mais baixo do Modern Warfare 4 (PC Gamer, 23 out 2026, campanha, com Ryzen 7 7800X3D). Pela minha estimativa, a RX 580 rende uns 45 a 50% disso: algo como **30 a 35 FPS** nativos.
- **Com FSR no modo Desempenho** (o jogo desenha em 720p e estica pra 1440p, um quarto dos pixels), a conta dá uns **60 a 70 FPS desenhados**, se a CPU acompanhar. Fica no limite. Esse é o caminho principal.
- **Com geração de quadros**, os 70 na tela são bem prováveis: ~55 desenhados viram ~100 mostrados. Mas a geração não deixa o jogo mais responsivo: a sensação de mira continua a dos ~55, com um pouco mais de atraso.
- Tudo acima é **estimativa**. O roteiro do fim diz se fechou no teu PC.

## O que conferi na fonte

| Ponto | O que a fonte diz |
|---|---|
| Versão atual | O Warzone passou pro Modern Warfare 4 na Temporada 1, em 6 nov 2026 (blog oficial do Call of Duty, 2 nov 2026). Mapas: Hajin e Zodiac; Verdansk e Rebirth voltam durante a temporada. |
| RX 580 suportada? | Sim, acima do mínimo. A página oficial de requisitos do Warzone pede no mínimo uma **RX 470** com 3 GB de VRAM, 8 GB de RAM e Ryzen 5 1400. O recomendado (60 FPS no Alto) é RX 6600 XT, 12 GB de RAM e Ryzen 5 1600X. A página do MW4 dá o mesmo mínimo e não fala em cortar a Polaris. |
| Segurança | **TPM 2.0 e Secure Boot são obrigatórios** pra jogar Warzone no PC (página oficial de requisitos). |
| Driver | A página do Warzone recomenda o AMD 25.12.1; a do MW4, o 26.7.1. A Polaris recebe o ramo legado (o de 3 dez 2026 que a gente adaptou). Recomendado não é mínimo: o jogo roda, mas pode avisar que o driver é antigo. |
| Upscaling e geração | O MW4 traz "AMD FSR Redstone", DLSS 4.5 e XeSS 3 (blog oficial, set 2026). O beta já tinha FSR 4 e geração de quadros FSR no menu (GameGPU, ago 2026). |

### O que roda na RX 580

- **FSR 4 (com IA): não.** Precisa de RX 9000, ou RX 7000/6000 com o driver 26.10.1 (FSR 4.1). Polaris fica de fora.
- **FSR "comum" (FSR 3.1 ou anterior, sem IA): deve rodar.** Ele não depende de hardware especial. Não confirmei se o menu do MW4 oferece essa versão quando a placa não aguenta o FSR 4. **Confira no menu Gráficos → Upscaling** qual opção aparece pra você.
- **Geração de quadros FSR do jogo:** se aparecer ativável no menu, é o jeito mais limpo. Não confirmei se libera na Polaris.
- **XeSS:** existe, mas em placa antiga costuma custar mais que o FSR. Não confirmei na RX 580; prefira o FSR.
- **DLSS:** só NVIDIA.
- **Plano B pra geração: Lossless Scaling com a Vega 7** gerando os quadros (camada 7 do `META-50.md`). Ele captura a tela sem mexer no jogo, mas **não achei confirmação da Activision de que é permitido**. Em 1440p a Vega 7 pode não dar conta. Use só se o FSR do jogo não liberar a geração, e por sua conta.

## Antes de tudo: o que não fazer no Warzone

O anticheat do Warzone (Ricochet) roda no kernel e o jogo exige Secure Boot. Então:

- **Nada de modo de teste nem de assinatura desligada.** Com o Secure Boot ligado, o Windows nem deixa ligar o modo de teste. Use só o pacote do driver oficial intacto (`nula-win driver`, o caminho padrão do `DRIVER-NULA.md`). A opção com INF mexido (F7) fica fora pro Warzone.
- **`nula-win fixar` no Warzone: não.** Ele abre o processo do jogo pra mudar afinidade, e um anticheat de kernel pode ver isso como suspeito. Use o `fixar` só nos programas de fundo (Discord, navegador → CCX 1, prioridade "abaixo").
- **`nula-win prioridade` no .exe do Warzone: não.** É só uma chave de registro, mas não vale o risco por um ganho pequeno.
- **DXVK: não se aplica** (o jogo é DirectX 12, e o `nula-win dxvk` já recusa jogo com anticheat).
- **NulaOS:** o Warzone não roda no Linux. Se você desligou o Secure Boot na BIOS por causa do NulaOS, precisa religar pra jogar.

## O plano, em ordem de ganho

| # | Camada | Ganho esperado (desenhado) | Mostrado | Observação |
|---|---|---|---|---|
| 1 | Preset baixo do jogo (Mínimo ou Básico) | base | igual | O PC Gamer viu pouca diferença entre Mínimo, Básico e Equilibrado na 3060 Ti. Na RX 580 o corte deve pesar mais. Suba "Qualidade de detalhes" pra Alto se o mato ficar quadrado. |
| 2 | FSR Desempenho (720p → 1440p) | **+70 a 110%** contra o nativo | igual | O maior ganho. Na 3060 Ti, só o DLSS Qualidade já deu +52%. Se ficar mole demais, tente Equilibrado. |
| 3 | RAM em dois canais e XMP (`nula-win memoria`, `RAM-4600G.md`) | +5 a 25% quando a CPU limita | igual | No Warzone, com upscaling, quem segura o FPS passa a ser mais a CPU. É aqui que a RAM pesa. |
| 4 | Driver oficial + `nula-win driver depois forte`, `msi`, `timer` | +0 a 3%, 1% low um pouco melhor | igual | Só ajustes de fundo; não mexe no jogo. |
| 5 | Programas de fundo no CCX 1 (`nula-win fixar Discord.exe --ccx 1 --prioridade abaixo`) | 1% low um pouco melhor | igual | Só nos programas de fundo, nunca no jogo. |
| 6 | Undervolt da RX 580 (Adrenalin → Desempenho → Ajuste) | +0 a 5% | igual | Só ganha se a placa cai de clock por calor ou limite de energia. Volta no "Restaurar padrão". |
| 7 | ReBar (`nula-win rebar` + BIOS) | −5 a +10% | igual | Na Polaris é extraoficial. Medir; se piorar, `nula-win desfazer`. |
| 8 | Geração de quadros (FSR do jogo; plano B Lossless Scaling) | −5 a −15% | **+60 a 90%** | Garante 70 na tela. A resposta ao mouse continua a do FPS desenhado. |

Ganho das camadas 2 e 8 é estimativa minha; o resto vem do `META-50.md`.

**Se nada disso der 70 desenhados:** a contrapartida concreta é a placa. O próprio Warzone recomenda a RX 6600 XT pra 60 FPS no Alto, e da RX 6000 pra cima o FSR 4.1 com IA funciona, que é bem mais nítido que o FSR comum em 1440p.

## Roteiro de teste (uns 60 a 75 min)

Prepare (uma vez):
1. `msinfo32` → confirme "Estado da Inicialização Segura: Ativado". Sem isso o jogo nem abre.
2. Cabo do monitor na **RX 580**, não na placa-mãe.
3. Configurações do Windows → Sistema → Tela → Gráficos → o Warzone em "Alto desempenho".
4. CapFrameX instalado (como no `COMECE-AQUI.md`). Se quiser ver se a CPU está limitando, grave também com o **PresentMon** da Intel: o CSV dele tem a coluna `MsGPUBusy`, e o `comparar.py` usa ela pra mostrar a "GPU ocupada".
5. `nula-win memoria` e corrija a RAM primeiro se ele reclamar (`RAM-4600G.md`).

Como medir: mesma partida de **Ressurgência**, do pouso até uns **90 s** de jogo, no mesmo lugar do mapa. 3 rodadas por teste. Se o menu de Gráficos tiver um teste de desempenho próprio, use ele: é mais repetível. Renomeie os arquivos `WZ0-1.json`, `WZ0-2.json`... como no `COMECE-AQUI.md`.

| Teste | O que muda | O que anotar |
|---|---|---|
| WZ0 | 1440p nativo, preset Mínimo, sem upscaling | base |
| WZ1 | + FSR Qualidade | |
| WZ2 | FSR Equilibrado | |
| WZ3 | FSR Desempenho | é aqui que os 70 devem aparecer ou não |
| WZ4 | o melhor de WZ1–WZ3 + camadas 4 e 5 | |
| WZ5 | WZ4 + undervolt | |
| WZ6 | WZ4 (ou WZ5) + geração de quadros | o CapFrameX conta os quadros gerados; o desenhado é **metade** do que ele mostrar com geração x2 |

Depois rode:

```
python teste/comparar.py --base WZ0 --meta 70 WZ*.json
```

A coluna "Meta 70" diz quem chegou. Se aparecer "GPU ocupada" abaixo de ~85% no WZ3, quem segura é a CPU: aí a camada 3 (RAM) vale mais que baixar mais a resolução.

Me manda a tabela que eu ajusto o próximo passo.

## Fontes

- Requisitos do Warzone (Activision, página datada 03/11/26, lida em 12 dez 2026): support.activision.com/warzone-2/articles/pc-system-requirements-for-warzone-2
- Requisitos e tecnologias do MW4 (blog oficial, set 2026): callofduty.com/blog/2026/09/call-of-duty-modern-warfare-4-pc-trailer-tech-specs-features
- Temporada 1 do Warzone no MW4 (blog oficial, 2 nov 2026): callofduty.com/blog/2026/11/call-of-duty-modern-warfare-4-warzone-season-1
- MW4 na RTX 3060 Ti, FPS por preset em 1440p (PC Gamer, 23 out 2026)
- FSR 4 e geração de quadros no beta do MW4 (GameGPU, 22 ago 2026)
- FSR 4.1 na RX 6000 com o driver 26.10.1 (eTeknix, Guru3D)
