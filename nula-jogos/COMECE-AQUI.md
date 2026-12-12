# Comece aqui: o teste da manhã

O caminho mais curto pra saber o que vale no teu PC. Dá umas 2 horas no Windows. Mude uma coisa por vez e anote tudo no `ROTEIRO-JOGOS.md`.

**Antes de tudo**
1. Escolha 2 jogos: um com benchmark embutido (ex.: Shadow of the Tomb Raider) e o que você mais joga.
2. Instale o CapFrameX e, se quiser medir a geração de quadros, o Lossless Scaling.
3. Abra um terminal de administrador na pasta do `nula-win.exe`.
4. Rode `nula-win checar`. Tem que aparecer a RX 580 e "nenhum ajuste aplicado".
5. Rode `nula-win memoria`. Se disser "um pente só", "mesmo canal" ou falar do XMP, isso é o primeiro ganho barato: veja `RAM-4600G.md` antes de medir.

**Rodada 1: base (W0)**
- Jogo em 1080p, do jeito de sempre. 3 rodadas de 60 s no CapFrameX. Ele dá nome automático aos arquivos (pasta Documentos\CapFrameX\Captures); renomeie pra `W0-1.json`, `W0-2.json`, `W0-3.json`. O mesmo vale pras próximas rodadas.

**Rodada 2: driver e ajustes (W4)**
1. Baixe o Adrenalin 26.12.1 do site da AMD e rode `nula-win driver conferir CAMINHO_DO_INSTALADOR`. Só siga se ele disser "pacote intacto".
2. Instale em "Mínima".
3. `nula-win driver depois forte`, reinicie e meça `W4-1..3`.

**Rodada 3: geração de quadros na Vega (C3)**: é o que mais pode dar os +50%
1. Ligue o multi-monitor da integrada na BIOS e passe o cabo do monitor pra placa-mãe (passo a passo no `META-50.md`).
2. No Lossless Scaling: LSFG 3, x2, GPU preferida = a integrada, "Draw FPS" ligado.
3. Meça `C3-1..3` e anote à mão o FPS mostrado (segundo número do Draw FPS).
4. Grave 10 cliques em câmera lenta no celular pra latência (como no roteiro).

**Rodada 4, se sobrar tempo: FSR 900p (C1) e as extras X1 a X6**

**No fim** (precisa do Python instalado)
```
python3 teste/comparar.py --base W0 PASTA_DOS_LOGS\*
```
Cole a tabela no chat. Pra voltar tudo: `nula-win desfazer tudo` e reinicie. O cabo do monitor volta pra RX 580 se você não for manter a geração de quadros.

**No NulaOS, num outro dia:** `nula-turbo --auto --mango %command%` nos jogos da Steam e `python3 teste/comparar.py` nos logs de `~/bench`, renomeados com a variante na frente (`T0-1.csv`...).
