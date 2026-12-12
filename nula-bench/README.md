# nula-bench 0.1.0

Medições reproduzíveis do NulaOS, num binário só em Rust (dependências: libc e serde). Cada medição imprime JSON e, com `--saida ARQ`, acrescenta uma linha em ARQ, pra juntar depois com `nula-bench comparar`.

| comando | o que mede |
|---|---|
| `nula-bench boot` | quanto o kernel levou até chamar o init e quanto o resto levou até agora (lê `/dev/kmsg` e `/proc/uptime`). Rode no fim do boot: o serviço `nula-bench-boot` registra em `/var/log/nula-bench/boot.jsonl`; pra medir até a área de trabalho, ponha `nula-bench boot --registrar ~/.local/state/nula-bench/boot.jsonl` no `spawn-at-startup` do niri. O tempo do firmware fica de fora (sem systemd-boot o Linux não vê). |
| `nula-bench repouso` | RAM usada (MemTotal − MemAvailable), anônima, cache, soma do PSS dos processos, swap, CPU e pressão de memória com o sistema parado, e os 10 processos que mais gastam. `--esperar 60 --janela 30` depois do login. |
| `nula-bench abrir -n 10 [--frio] -- programa args` | tempo de abrir um programa: até ele sair, ou, com `--pronto 'comando'`, até o comando dar certo (ex.: `--pronto 'niri msg -j windows \| grep -q foot'` pra esperar a janela). `--frio` limpa o cache de disco antes de cada vez (root). |
| `nula-bench pressao` | o que acontece quando a memória aperta (abaixo). |
| `nula-bench comparar ARQ...` | tabela em markdown com a mediana das repetições, por cenário e rótulo. |

## pressao

Sobe, como processos separados (pra o matador de OOM poder escolher entre eles como num sistema de verdade):

- **jogo**: `--jogo` MiB de conjunto ativo, tocado a 60 quadros/s (o conjunto inteiro passa a cada 8 quadros). Mede o intervalo entre quadros: 16,7 ms é perfeito; acima de 33,4 ms é um engasgo.
- **apps de fundo**: `--fundo` MiB divididos em `--apps` processos, com memória quase parada (2% tocados por segundo), como um navegador com abas abertas.
- **comilão** (com `--comilao MIB/s`): um vazamento que cresce até alguém matar.
- **balão** (com `--ram-alvo MIB`): trava RAM com mlock pra simular uma máquina menor.

Os dados comprimem por volta de 2x com lzo e 3x com zstd (`--aleat 0.3`, 10% de páginas zeradas), perto do que se vê em memória de navegador e jogo.

Enquanto isso mede: quadros (p50, p99, máximo, % engasgados), tempo de abrir `/bin/true` a cada 250 ms (p99, máximo), pressão de memória PSI (some/full, e o pior avg10), swap que entrou e saiu, maior congelamento do próprio medidor, quanto o comilão cresceu antes de morrer, quanto tempo o sistema ficou com a RAM abaixo do limiar até o vazamento morrer (`reacao_ms`), quem morreu e com qual sinal. Se alguém morrer antes das cargas terminarem de encher a memória, a rodada sai com `morreu_ao_abrir: true` e a lista de mortes.

Dois cenários prontos em `experimentos/rodar-memoria.sh` (pensados pra 16 GB):

- **aperto**: jogo de 4 GiB + 12 GiB de apps de fundo (passa da RAM; a swap tem que segurar). Ninguém deveria morrer.
- **vazamento**: jogo de 4 GiB + 6 GiB de fundo + comilão a 400 MiB/s. Só o comilão deveria morrer, e cedo.

```
sudo nula-bench-memoria resultado.jsonl 3 "zram zswap" "earlyoom nula-oom" "aperto vazamento"
nula-bench comparar resultado.jsonl
```

Configurações de memória que o script sabe montar: `nada` (sem swap), `zram` (zram com metade da RAM, swappiness 180, igual ao nula-tune), `zswap` (zswap + swapfile de metade da RAM, swappiness 100), `zramdisco` (zram + swapfile do tamanho da RAM atrás, prioridade −2, o que o `nula-sb hibernacao` deixa ligado) e `zswapgrande` (zswap + o mesmo swapfile do tamanho da RAM). Matadores: `kernel` (nenhum), `earlyoom`, `nula-oom`. Compressor: `ZRAM_ALG=` e `ZSWAP_ALG=` (padrão lz4).

O script troca a configuração de memória entre as rodadas (desliga e religa swap, zram e zswap), então rode numa sessão sem nada importante aberto.

Resultados e a decisão de memória do NulaOS: `MEMORIA.md`.
