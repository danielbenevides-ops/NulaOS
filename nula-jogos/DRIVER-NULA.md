# Driver Nula pra Windows: o oficial de 3 dez 2026, adaptado

A ideia: pegar o driver oficial da AMD pra Polaris (26.12.1, 3 dez 2026), **sem mexer em nenhum arquivo dele**, e fazer em volta tudo que o R-ID faz. Assim a assinatura continua valendo e o anti-cheat não reclama.

O `nula-win.exe` faz isso em 3 passos. Nenhum arquivo da AMD vai junto: você baixa o instalador no site da AMD.

```
nula-win driver conferir C:\Users\dani\Downloads\amd-software-....exe
   (instalar com o Setup.exe da AMD, opção "Mínima")
nula-win driver depois forte
nula-win rebar          (opcional, ver abaixo)
```

## O que cada passo faz

**1. `driver conferir`** (não muda nada no PC):
- confere se o instalador tem assinatura válida da AMD (pelo PowerShell do Windows); se não tiver, para;
- abre o instalador com o 7-Zip. Sem 7-Zip: rode o instalador da AMD, ele extrai sozinho em `C:\AMD`, feche e aponte pra essa pasta;
- acha os INF de vídeo e mostra se cobrem a tua RX 580 (DEV_67DF) e a Vega do 4600G (DEV_1636), lendo os IDs do teu PC;
- confere cada INF e cada arquivo contra o catálogo assinado (.cat). Calcula os mesmos hashes que o Windows usa (SHA-1, SHA-256 e o hash Authenticode de .sys/.dll);
- lista os componentes do instalador e marca os que não servem pra jogo.

Serve também pra checar um driver da comunidade antes de instalar: se ele mexeu no INF, aparece "MEXIDO".

**2. Instalar** pelo próprio Setup.exe da AMD, opção "Mínima". Tirar pastas de dentro do instalador não quebra assinatura, mas pode quebrar o instalador, então o corte é feito depois.

**3. `driver depois [seguro|forte|extremo]`:**
- desliga as tarefas AMD de fundo: telemetria (AUEP), procurar atualização, AMD Link e ReLive ligando com o Windows. Mantém a que abre o Adrenalin;
- aplica o nível do nula-win (Modo de Jogo, MMCSS, ULPS, deep sleep etc.);
- grava tudo num diário. `nula-win desfazer tudo` liga as tarefas de volta e devolve cada valor do registro.

**`rebar`:** liga o Resizable BAR na RX 580 pelo driver, com as mesmas 3 chaves que o R-ID usa (`KMD_EnableReBarForLegacyASIC`, `KMD_RebarControlMode`, `KMD_RebarControlSupport`). Precisa também de Above 4G Decoding e Re-Size BAR ligados na BIOS da placa-mãe, com CSM desligado. Se a tua RX 580 for de 4 GB, alguns jogos podem quebrar. Confira no GPU-Z e, se der problema, rode `nula-win desfazer`.

## R-ID x Nula

| O que o R-ID tem | No Nula | Situação |
|---|---|---|
| Driver base 25.3.1 (mar 2025) | Oficial 26.12.1 (3 dez 2026) | **melhor**: 21 meses mais novo |
| Assinatura própria ("Cross-Link", não confirmei como funciona) | Pacote intacto, assinatura da AMD/Microsoft | **melhor**: anti-cheat e Windows Update sem surpresa |
| ReBar "Enable with ASIC" | `nula-win rebar`, mesmas chaves | igual, com volta atrás |
| Menu de ajustes (stutter mode, ULPS etc.) | Níveis do nula-win | parecido; não pus os de efeito desconhecido (FBC, flip queue, preemption) |
| Perfis MiniPort (Mínimo, Core...) | Instalação "Mínima" + `driver enxugar` | igual |
| FlexArch (drivers separados APU/placa) | Desnecessário se o pacote oficial cobre as duas (o `conferir` mostra no teu arquivo) | igual |
| AFMF (geração de quadros do driver) | Não roda em Polaris. No lugar: geração de quadros na Vega do 4600G (ver `META-50.md`) | **melhor**: não pesa na RX 580 |
| HyprRX | Anti-Lag e Chill do Adrenalin + `META-50.md` | parcial |
| DXNAVI, Mantle nativo, OpenGL beta | Fora. DXNAVI troca o driver DX11 por um feito pra outra arquitetura; Mantle não tem jogo novo; o OpenGL novo já vem no oficial | de propósito |
| (não tem) | Conferência do pacote, diário com volta atrás, versão Linux | **só no Nula** |

## E mexer no INF?

Não fiz e não recomendo. Testei aqui com um pacote de driver real assinado pela Microsoft (o ViGEmBus, que tem o mesmo esquema de catálogo):
- original: o INF e o .sys batem com o catálogo;
- mudei **uma linha** do INF: o INF saiu do catálogo na hora.

O que isso causa:
- **Instalação:** o Windows não aceita o pacote como assinado. Só instala se você reiniciar com "Desabilitar imposição de assinatura de driver" (F7 nas opções de inicialização), ou com o modo de teste ligado.
- **Anti-cheat:** o .sys tem assinatura própria embutida (confirmei no ViGEmBus: assinado pelo "Microsoft Windows Hardware Compatibility Publisher"), então ele continua carregando. Mas se você ligar o modo de teste em vez de usar o F7 uma vez, o Vanguard e o FACEIT recusam abrir.
- **Ganho:** nenhum pra ti. O pacote da AMD pra Polaris/Vega deve listar a RX 580 e a Vega do 4600G (não consegui baixar o 26.12.1 aqui pra ver; o `conferir` mostra no teu arquivo), e os ajustes que o R-ID põe no INF dá pra pôr no registro depois de instalar, que é o que o nula-win faz.

Se um dia precisar (ex.: um ID que o oficial não lista), o caminho é o F7, só uma vez e nunca o modo de teste. Depois, rode `nula-win driver conferir` no pacote pra saber exatamente o que foi mexido.
