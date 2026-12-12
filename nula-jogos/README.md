# nula-jogos

O que dá pra tirar a mais da RX 580 e do Ryzen 5 4600G em jogos, no Windows 11 e no NulaOS. Tudo é opcional e dá pra desfazer.

## O que tem aqui

| Parte | O que faz | Ganho | Medido ou estimado |
|---|---|---|---|
| `windows/bin/nula-win.exe` | Ajustes de registro em 3 níveis, com diário e `desfazer` | 0 a 5% no 1% low | Estimado (não rodei no Windows) |
| Undervolt (Windows e Linux) | Menos tensão na RX 580 | Menos calor e watts; FPS igual ou um pouco maior | Estimado |
| `linux/pacote/mesa-radv-nula-*.xbps` | Driver Vulkan com PGO, opt-in por jogo | Compila shaders 7,6% mais rápido: menos engasgo na 1ª vez | **Medido** sem GPU (Polaris simulada) |
| `linux/srcpkgs/mesa-radv-nula/` | Receita xbps-src pro Mesa 26.3.2 com PGO | Igual ao de cima, mais o anti-lag do 26.3 | Não rodada no xbps-src real |
| `ROTEIRO-JOGOS.md` + `teste/engasgos.py` | Como medir no teu PC | — | — |

Guias:
- `WINDOWS.md`: qual driver usar, nula-win, undervolt, timings da memória e por que não tem driver de kernel próprio.
- `LINUX.md`: nula-radv, ppfeaturemask, undervolt.
- `FONTES.md`: de onde veio cada coisa, com datas.

## Resumo honesto

- Os drivers da comunidade estão parados: o R-ID desde mar 2025, o NimeZ desde 2022. O oficial da AMD pra Polaris saiu em 3 dez 2026.
- Um driver de kernel próprio não carrega no Windows 11 sem assinatura da Microsoft. O jeito de contornar quebra os anti-cheats. A contrapartida é o `nula-win`, em modo usuário, que faz a parte útil dos drivers da comunidade (os ajustes) e volta atrás com um comando.
- Nada disso muda muito o FPS médio, porque a RX 580 é o limite. O ganho real está no 1% low, nos engasgos e no calor. **FPS só dá pra medir no teu PC**, com o `ROTEIRO-JOGOS.md`.

## Como foi testado aqui

- `nula-win`: 9 testes automáticos num registro de mentira (aplicar, empilhar, desfazer, falha no meio, tabela de energia). Compila pra Windows (`x86_64-pc-windows-gnu`), mas o Wine do container quebrava em qualquer programa, então o `.exe` não rodou.
- `mesa-radv-nula`: compilado, empacotado, extraído de novo e testado com 16 pipelines (0 falhas).
- Medições de PGO: ver `FONTES.md`.

Compilar o nula-win de novo: `cd windows/nula-win && cargo build --release --target x86_64-pc-windows-gnu`.
