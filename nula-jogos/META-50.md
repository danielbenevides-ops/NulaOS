# Meta: +50% de desempenho

**Resumo honesto:** driver e registro sozinhos dão poucos por cento. Os +50% só fecham somando camadas, e o que mais pesa é usar as **duas** GPUs do teu PC: a RX 580 desenha o jogo e a Vega do 4600G gera os quadros extras.

Três números diferentes, que eu nunca misturo:
- **FPS renderizado:** quadros que o jogo de fato desenha. Define a resposta ao mouse.
- **FPS exibido:** o que aparece na tela, contando quadros gerados. Define a fluidez.
- **Latência:** tempo do clique até a tela. Geração de quadros aumenta a latência.

## Camadas

Todas as porcentagens são **estimativas** (fonte ou motivo ao lado), menos a do nula-radv, que medi. O roteiro mede todas no teu PC.

| # | Camada | Renderizado | Exibido | Latência | Base da estimativa |
|---|---|---|---|---|---|
| 1 | Driver oficial 26.12.1 + `nula-win driver depois forte` | +0 a 3% (1% low +0 a 5%) | igual | igual ou menor | ajustes de prioridade e energia; ganho pequeno em todo lugar |
| 2 | ReBar (`nula-win rebar` + BIOS) | −5 a +10%, depende do jogo | igual | igual | relatos de usuários na Polaris; em alguns jogos piora |
| 3 | Undervolt + limite de energia | +0 a 5% | igual | igual | só ganha se a placa estava caindo de clock por calor |
| 4 | Timings da VRAM (mod de BIOS, **opcional, risco**) | +3 a 8% | igual | igual | relatos de "strap mod" na Polaris; ver aviso no WINDOWS.md |
| 5 | RAM em dual channel e 3200 MHz ou mais (`nula-win memoria` confere; guia em `RAM-4600G.md`) | +5 a 25% em jogo preso na CPU; ~0 em jogo preso na GPU | igual | menor | o 4600G é sensível à memória; também ajuda a Vega na camada 7 |
| 6 | Upscaling FSR 1: 1600x900 → 1080p | +20 a 35% | igual ao renderizado | menor | ~30% menos pixels; imagem um pouco mais mole |
| 6b | Upscaling FSR 1: 1280x720 → 1080p | +40 a 70% | igual ao renderizado | menor | ~55% menos pixels; imagem bem mais mole |
| 7 | Geração de quadros x2 na Vega (Windows, Lossless Scaling) | ~0 (a RX 580 não faz o trabalho) | **+80 a 100%** | +1 quadro base + 3 a 5 ms | guia de duas GPUs do Lossless Scaling |
| 7L | Geração de quadros x2 no NulaOS (lsfg-vk, na própria RX 580) | −10 a −25% | +50 a 80% | +1 quadro base | o lsfg-vk ainda não divide entre duas GPUs (está em desenvolvimento) |
| 8 | `nula-radv` (NulaOS) | ~0 | igual | menos engasgo na 1ª vez | **medido:** compila shaders 7,6% mais rápido |
| 9 | Interrupção MSI (`nula-win msi`) | ~0 | igual | igual ou um pouco menor | o driver da AMD quase sempre já liga sozinho; o comando primeiro só confere |
| 10 | Timer global de 1 ms (`nula-win timer`, Windows 11) | ~0; tira o teto de 64 FPS em jogo que não pede timer | igual | igual | desde o Windows 10 2004 o timer é por processo |
| 11 | Prender o jogo num CCX (`nula-win fixar`, `nula-turbo --ccx`) | **−15 a +5%** | igual | igual | no Renoir a troca entre CCX já é rápida (~46 ns) e prender corta o jogo pra 3 núcleos. Uso melhor: mandar Discord e navegador pro CCX 1 com prioridade "abaixo" |
| 12 | DXVK 2.6 em jogo DirectX 9 antigo (Windows) | 0 a +50%, e bem menos engasgo | igual ao renderizado | igual | caso conhecido: GTA IV. Em DX11 o driver da AMD costuma empatar ou ganhar. Só jogo offline |
| 13 | NTSYNC no Proton (`nula-turbo --ntsync`) | ~0 a +5% | igual | igual | teste no CachyOS: FPS quase igual, mas carregamento muito mais rápido em alguns jogos e um pouco pior em outros |

Notas:
- **Sem Curve Optimizer:** a AMD lista o recurso só pra Ryzen 5000 e Threadripper PRO 5000WX. O 4600G (Renoir) fica de fora. Se a BIOS deixar, o que resta é PBO e memória.
- **RSR não roda na RX 580** (exige RX 5000 ou mais nova). No Windows, o upscaling vem do FSR dentro do jogo ou do Lossless Scaling; no NulaOS, do gamescope (`nula-turbo --fsr`).
- **O que não entrou:** DXVK 2.7 ou mais novo (não roda na RX 580 com o driver do Windows, falta VK_KHR_maintenance5); desligar MPO (relatos de que não faz efeito no Windows 11); desligar "otimizações de tela cheia" (o Lossless Scaling precisa do jogo em janela sem borda, então isso atrapalha a camada 7).
- **A Vega 7 aguenta?** Uma Vega 8 de notebook (parecida com a tua Vega 7, que roda a 1900 MHz) chega a uns 220 FPS exibidos com o Lossless Scaling x2. Pra 1080p a 120 FPS deve sobrar. Se faltar, baixe o "Flow scale" pra 50–75%. Isso é estimativa: o roteiro mede.

## Soma esperada por tipo de jogo (estimativa)

Juntar camadas multiplica, não soma. Os números abaixo são a faixa provável, não promessa.

| Tipo de jogo (exemplo) | Camadas | Renderizado | Exibido | Bate +50%? |
|---|---|---|---|---|
| AAA pesado preso na GPU, ~40 FPS (Cyberpunk, RDR2) | 1+2+3+6 (900p) + 7 | +25 a 55% | **+130 a 200%** (ex.: 40 → 50–60 renderizados → 100–120 exibidos) | exibido sim; renderizado só com 6b (720p) |
| Médio, ~60 FPS (Forza Horizon 5, Elden Ring) | 1+2+3+7 | +5 a 15% | **+90 a 110%** (até o limite do monitor) | exibido sim |
| Competitivo preso na CPU, 150+ FPS (CS2, Valorant) | 1+5+10, e programas de fundo no CCX 1 (11) | +5 a 25% | igual | **não**. Geração de quadros aumenta a latência; aqui só memória e CPU ajudam |
| DirectX 9 antigo que engasga (GTA IV) | 1+12 | 0 a +50% e engasgo some | igual | às vezes, e só offline |
| Leve que já bate o limite do monitor | 1 | — | — | não precisa |

**Atenção a anti-cheat:** o Lossless Scaling funciona por captura de tela, sem injetar nada no jogo, mas em competitivo ele não vale a pena por causa da latência. Não use em jogo ranqueado.

## Como montar cada camada

### Geração de quadros com as duas GPUs (Windows)
1. **BIOS:** deixe a GPU integrada ligada junto com a placa de vídeo (nome comum: "IGFX Multi-Monitor" ou "Integrated Graphics: Force"). Memória da integrada (UMA Frame Buffer) em 2 GB, se tiver a opção.
2. **Cabo do monitor na placa-mãe** (saída da Vega), não na RX 580. É ela que entrega a imagem final.
3. **Windows:** Configurações → Sistema → Tela → Gráficos: defina a RX 580 como GPU de alto desempenho padrão.
4. **Lossless Scaling** (pago, na Steam): em GPU & Display, escolha a "AMD Radeon(TM) Graphics" como GPU preferida. LSFG 3, x2, Flow scale 75%. Reinicie.
5. No jogo: tela cheia em janela, e limite o FPS do jogo na metade da taxa do monitor (ex.: 60 pra 120 Hz).
6. **Como voltar:** cabo de volta na RX 580 e feche o Lossless Scaling. Nada fica instalado no driver.

O FreeSync continua: a Vega do 4600G suporta.

### NulaOS
```
nula-turbo --fsr 900 --gq 2 --radv %command%
```
- `--fsr 900|720`: gamescope com FSR 1;
- `--gq 2|3`: geração de quadros com lsfg-vk (precisa do Lossless Scaling comprado na Steam e do lsfg-vk instalado);
- `--radv`: o driver Vulkan com PGO;
- `--mango`: grava o log pra medir.

Use uma opção de cada vez no teste, pra saber o que cada uma vale. O `lsfg-vk-cli benchmark` mede quanto a geração de quadros custa na tua RX 580.

### Memória do 4600G
- Dois pentes, um em cada canal (manual da placa-mãe, geralmente A2 e B2).
- Ligue o perfil XMP/DOCP na BIOS. Se travar, volte pro padrão: a BIOS tem "Load Optimized Defaults".
