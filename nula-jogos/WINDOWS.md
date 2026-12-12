# Nula pra Windows (RX 580 + Ryzen 5 4600G)

Tudo aqui roda em modo usuário e dá pra desfazer. Nada mexe no kernel, nada desliga a checagem de assinatura do Windows.

## Por que não tem um "driver Nula" de kernel

- **Assinatura:** o Windows 11 só carrega um driver de kernel assinado pela Microsoft (passa pelo portal de hardware da Microsoft, com certificado EV de empresa). Um driver feito do zero, em Rust ou em C, não carrega sem isso.
- **O jeito de contornar quebra tudo:** ligar o modo de teste (`bcdedit /set testsigning on`) ou desligar a checagem faz anti-cheats como Vanguard, EAC e BattlEye recusarem abrir o jogo. Também abre uma porta para malware de kernel.
- **Onde está o ganho de verdade:** os drivers da comunidade (R-ID, NimeZ, Amernime) não reescrevem o driver da AMD. Eles juntam o driver oficial assinado com outras peças e ajustes de registro. O `nula-win` faz a parte dos ajustes, com diário e volta atrás.

## 1. Qual driver usar

| Opção | Versão | Data | Quando usar |
|---|---|---|---|
| **AMD oficial (Polaris/Vega)** | 26.12.1 | 3 dez 2026 | Padrão. Assinado, anti-cheat ok, correções recentes (ex.: escrita no SSD em repouso). |
| **R-ID Hybrid** | 25.3.1-R2 | último no SourceForge em 10 mar 2025 | Só se quiser testar. Separa driver do APU e da RX 580 (FlexArch). |
| NimeZ | 22.7.1 | 2022 | Antigo demais. Não vale. |

Pra adaptar o oficial e deixar ele melhor que o R-ID sem quebrar a assinatura, veja `DRIVER-NULA.md` (`nula-win driver conferir` e `nula-win driver depois`).

**Regra de segurança:** se um instalador da comunidade pedir modo de teste, desligar a assinatura ou desligar o Secure Boot, **não use**. Volte pro oficial.

Pra trocar de driver com volta garantida: crie um ponto de restauração, rode o DDU em modo seguro e instale o outro driver. Guarde o instalador do oficial 26.12.1 numa pasta antes de começar.

## 2. nula-win (ajustes com volta atrás)

`windows/bin/nula-win.exe` (445 KB, sem dependências). Rode num terminal **como administrador**.

```
nula-win checar                  # mostra o estado atual e o que mudaria, sem mexer em nada
nula-win aplicar seguro --ensaio # simula e mostra cada valor antigo -> novo
nula-win aplicar seguro          # aplica
nula-win desfazer                # volta o último aplicar
nula-win desfazer tudo           # volta todos, do mais novo pro mais velho
nula-win driver conferir ARQ     # confere o instalador da AMD (assinatura, INF intacto, se cobre tuas placas)
nula-win driver depois forte     # depois de instalar: desliga tarefas AMD de fundo + aplica o nível
nula-win rebar                   # Resizable BAR pra RX 580 (precisa ligar na BIOS também)
nula-win msi                     # confere se a placa usa interrupção MSI (msi ligar, se não usar)
nula-win memoria                 # pentes de RAM: dois canais? velocidade certa? (só lê)
nula-win timer                   # Windows 11: timer global de 1 ms
nula-win fixar discord.exe --ccx 1 --prioridade abaixo   # tira programa de fundo do caminho do jogo, só enquanto ele roda
nula-win prioridade discord.exe abaixo   # o mesmo, mas fixo: o Windows aplica toda vez que abre (`tirar` desfaz)
nula-win dxvk por JOGO.exe PASTA_DXVK   # DXVK 2.6.x num jogo DX9 antigo e offline; `dxvk tirar` volta
```

Perfis por jogo: `PERFIS.md`.

O que cada nível faz:

- **seguro:** liga o Modo de Jogo, desliga a gravação em segundo plano (Game DVR), dá prioridade de CPU e GPU para jogos no agendador multimídia e desliga a telemetria do driver.
- **forte:** tudo do seguro, mais prioridade pro programa em primeiro plano (`Win32PrioritySeparation=0x26`), desliga o ULPS e o deep sleep do clock da RX 580 e muda o plano de energia para Alto desempenho.
- **extremo:** tudo do forte, mais trava a RX 580 no clock máximo e desliga o power gating. Esquenta mais e gasta mais luz em repouso. Só para teste curto.

Como ele se protege:
- Antes de mudar qualquer coisa, ele grava um diário em `%PROGRAMDATA%\NulaWin\` com os valores antigos, já salvo no disco.
- Se algo falhar no meio, ele desfaz sozinho o que já tinha mudado.
- Ele escolhe a RX 580 e ignora a Vega do APU. Se errar, use `--placa 0001` (o número aparece no `checar`).
- Os ajustes da placa só valem depois de reiniciar.

## 3. Undervolt e limite de energia (o maior ganho em calor e barulho)

A RX 580 vem com tensão alta de fábrica. Baixar a tensão costuma manter o clock estável por mais tempo, sem esquentar.

**Jeito simples (Adrenalin → Desempenho → Ajuste):**
1. Ajuste à mão: deixe o clock do último estado (P7) como veio e baixe só a tensão dele. Cada placa é diferente: comece uns 50 mV abaixo do padrão e desça de 25 em 25. Muitas RX 580 ficam estáveis entre 1100 e 1150 mV, mas isso é relato de usuários, não garantia.
2. Teste 15 minutos num jogo pesado. Se der tela preta ou travar, suba 25 mV.
3. **Como voltar:** botão "Restaurar padrão" no mesmo painel.

**Jeito avançado (MorePowerTool, grava a tabela de energia no registro):**
```
nula-win ppt salvar C:\nula\ppt-original.bin   # ANTES de abrir o MorePowerTool
(ajuste no MorePowerTool e clique em Write SPPT)
nula-win ppt voltar C:\nula\ppt-original.bin   # volta exatamente como estava
nula-win ppt fabrica                           # apaga a tabela e o driver volta pro padrão da BIOS da placa
```
Reinicie depois de cada mudança.

## 4. Timings da memória (opcional, risco alto)

O "memory timing level" do Adrenalin (Nível 1 ou 2) é seguro e reversível. Experimente primeiro, porque costuma dar um ganho pequeno sem risco.

Trocar os timings na BIOS da placa (Polaris Bios Editor + amdvbflash) **pode deixar a placa sem vídeo**. Só faça se:
- a sua RX 580 tem chave de BIOS dupla (dual BIOS) e você grava só na posição secundária;
- você salvou a BIOS original (`amdvbflash -s 0 original.rom`) em dois lugares;
- você sabe voltar: chave na BIOS boa, ligar, trocar a chave com o PC ligado e regravar a original.

Eu não incluí ferramenta pra isso. Fica como opção documentada, não recomendada.

## 5. Contrapartidas pro que a RX 580 não tem oficialmente

O caminho principal pra meta de +50% está em `META-50.md`: geração de quadros na Vega do 4600G, com a RX 580 só desenhando o jogo.

- **AFMF (geração de quadros do driver):** é só para RX 6000 ou mais nova. Contrapartidas:
  - FSR 3 frame gen via **OptiScaler**, em jogos que já têm DLSS/FSR/XeSS e não têm anti-cheat. Não confirmei se roda bem na Polaris; teste caso a caso.
  - **Lossless Scaling** (pago, na Steam), funciona em qualquer jogo em janela.
- **RSR:** exige RX 5000 ou mais nova. Contrapartida: FSR 1 dentro do jogo, ou o Lossless Scaling.
- **Anti-Lag:** o Radeon Anti-Lag clássico funciona na Polaris. Ligue no perfil de cada jogo.

## 6. O que ficou de fora de propósito

- O ajuste de MPO (`OverlayTestMode`) tem relatos de não fazer efeito no Windows 11 há cerca de um ano.
- Desligar mitigações de CPU (Spectre e afins): ganho pequeno no Zen 2 e abre falha de segurança.
- "Debloaters" que apagam serviços: difíceis de desfazer e quebram a atualização do Windows.
