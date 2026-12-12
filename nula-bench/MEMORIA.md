# Decisão de memória do NulaOS (12 dez 2026)

Duas perguntas que estavam abertas, respondidas com o `nula-bench pressao`:

1. **Matador de OOM: earlyoom ou nula-oom?** → **nula-oom**, com duas correções que o próprio teste mostrou.
2. **zram sozinho ou zswap + swapfile?** → **zram**, e o swapfile de hibernação do `nula-sb` fica **desligado** no dia a dia (só liga na hora de hibernar).

O que mudou no código (branch `nula-memoria`):

- `nula-defensivo/nula-oom`: espera a memória voltar depois de matar; mata também por pressão sustentada (PSI full ≥ 25% por 10 s seguidos com a RAM abaixo do limite); serviço com `-m 15 -s 15`.
- `nula-tune` 0.2_1: liga `nula-zram` + `nula-oom` (não liga o nula-oom se o earlyoom já estiver ligado).
- `nula-troca`: `nula-sb hibernacao` põe o swapfile no fstab com `noauto`; ganchos do `zzz` ligam antes de hibernar e desligam ao acordar; `nula-windows` conta o swapfile desligado como pronto.

## Como foi medido

VM na nuvem (Firecracker, 4 vCPU, 16 GB, kernel 6.18, disco virtio), compressor lzo-rle nos dois (o kernel daqui não tem zstd pro zswap, então zram e zswap usaram o mesmo). Limite dos dois matadores: 15% de RAM e de swap livres. Dados comprimem ~2x.

- **aperto**: jogo de 4 GiB tocado a 60 quadros/s + 12 GiB de apps de fundo quase parados. Passa da RAM; ninguém deveria morrer.
- **vazamento**: jogo de 4 GiB + 6 GiB de fundo + um processo vazando 400 MiB/s. Só ele deveria morrer, e cedo.

Configurações: `zram` (metade da RAM, swappiness 180, igual ao nula-tune), `zswap` (pool 20%, swapfile de metade da RAM, swappiness 100), `zramdisco` (zram + swapfile do tamanho da RAM atrás, prioridade −2, que é o que o `nula-sb hibernacao` deixava ligado) e `zswapgrande` (zswap + o mesmo swapfile). Medianas de 2 ou 3 rodadas. Dados crus em `medicoes/`.

## Vazamento

| config | comilão cresceu até (MiB) | tempo com RAM no fim (s) | quadro p99 (ms) | quadros engasgados | PSI full | jogo morreu |
|---|---|---|---|---|---|---|
| zram + kernel | 9581 | 26,9 | 52,3 | 4,6% | 34% | 0/3 |
| zram + earlyoom | 9010 | 21,0 | 49,2 | 3,5% | 30% | 0/3 |
| **zram + nula-oom** | **6324** | **12,5** | **36,0** | **1,4%** | **18%** | 0/3 |
| zram + nula-oom antigo | 9092 | 24,3 | 53,8 | 5,5% | 32% | **1/2** |
| zswap + earlyoom | 8949 | 21,8 | 50,1 | 3,9% | 30% | 0/3 |
| zswap + nula-oom | 6801 | 12,4 | 38,7 | 1,4% | 18% | 0/3 |
| zram + swapfile de hibernação + kernel | **25356** | **85,4** | 52,8 | 4,2% | 44% | 0/2 |
| zram + swapfile de hibernação + earlyoom | 21471 | 70,6 | 54,8 | 4,5% | 44% | 0/2 |
| zram + swapfile de hibernação + nula-oom | 6378 | 11,7 | 37,8 | 1,5% | 18% | 0/2 |
| zswap + swapfile grande + kernel | 17947 | 54,1 | 53,2 | 6,4% | 43% | 0/2 |
| zswap + swapfile grande + earlyoom | 15519 | 47,2 | 57,9 | 10,4% | 42% | 0/2 |
| zswap + swapfile grande + nula-oom | 6459 | 11,7 | 37,1 | 1,3% | 18% | 0/2 |
| sem swap + kernel | 7499 | 12,3 | 30,7 | 0% | 0% | **2/2** |

## Aperto (ninguém pode morrer)

Todas as configurações seguraram sem matar ninguém (0 mortes em 26 rodadas, nula-oom novo incluído). Quadro p99 de 27 a 31 ms e abrir um programa em 3 a 4 ms (p99) em todas: empate. Sem swap o aperto nem começa (falta memória).

O zswap precisou de ~3,6 GB de swap pro mesmo trabalho que o zram fez com ~2,75 GB, e parte disso foi pro disco.

## Por que essas escolhas

- **nula-oom**: corta o vazamento em ~12 s contra ~21 s do earlyoom, com o comilão 30% menor, metade dos engasgos e PSI full de 18% contra 30%. O earlyoom com zram espera a swap acabar, e com zram a swap só acaba quando a RAM já acabou.
- **As duas correções do nula-oom**: a versão antiga matou o jogo junto com o comilão em 1 de cada 2 rodadas (matava de novo ~80 ms depois, antes da memória voltar). A primeira tentativa de gatilho por PSI (avg10 ≥ 20 e depois ≥ 40) matou apps de fundo no aperto, porque encher a memória de uma vez dá 70 a 90% de pressão por uns 6 s; um vazamento fica em 35 a 50% sem parar. Daí a regra de 25% por 10 s seguidos (`medicoes/calibrar-psi40.jsonl` tem a tentativa errada).
- **zram e não zswap**: empatam no jogo e no tempo de abrir programas; o zram não escreve no SSD e não precisa de swapfile pra funcionar.
- **Swapfile de hibernação desligado**: com ele ligado atrás do zram, se o nula-oom não estiver rodando, um vazamento cresce até 21 a 25 GB e o PC fica 70 a 85 s com a RAM no fim antes de alguém matar. Com o zswap e o mesmo swapfile é parecido (47 a 54 s). Ligando só na hora de hibernar, os dois problemas somem e a hibernação continua igual (`resume=` e `resume_offset` não dependem do swapfile estar ligado no boot).

## O que esta VM não mostra (falta medir no PC)

- zstd: no Void o zram usa zstd (comprime ~3x em vez de ~2x). Deve ajudar o zram, não muda a ordem.
- SSD de verdade: aqui o disco é virtual; o custo do zswap escrevendo no disco pode ser maior ou menor.
- Gatilho PSI do kernel: aqui dá EINVAL; no Void como root deve funcionar, e aí o nula-oom acorda pelo kernel em vez de ler a cada segundo.
- Jogo de verdade e o nula-gamer ligado junto.
- Hibernar com os ganchos novos num btrfs real (testado aqui: o swapfile liga e desliga certo, o fstab fica `noauto`, e o `resume_offset` sai do `map-swapfile`; a hibernação em si não).

Pra repetir no PC, numa sessão sem nada aberto:

```
sudo nula-bench-memoria memoria-pc.jsonl 3 "zram zswap" "earlyoom nula-oom" "aperto vazamento"
nula-bench comparar memoria-pc.jsonl
```
