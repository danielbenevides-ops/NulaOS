# nula-tune 0.2_1

Ajustes de memória padrão do NulaOS, num pacote .xbps feito com o xbps-create em Rust (reconstruction/xbps-create/rust_faithful).

- `/etc/sv/nula-zram`: serviço runit que cria swap no zram (zstd, 50% da RAM, prioridade 100). Configura em `/etc/nula-tune.conf`.
- `/etc/sysctl.d/99-nula-tune.conf`: swappiness 180, page-cluster 0, watermark_boost_factor 0, watermark_scale_factor 125.
- INSTALL liga `nula-zram` e `nula-oom` em `/etc/runit/runsvdir/default` na primeira instalação (não em update). Se o earlyoom já estiver ligado, o nula-oom não é ligado (os dois juntos matariam ao mesmo tempo). REMOVE desliga o nula-zram.
- Depende de: nula-defensivo (pelo nula-oom), runit-void (pelo `pause`), util-linux (swapon -p).
- Por que nula-oom e não earlyoom: `nula-bench/MEMORIA.md`. As correções do nula-oom que foram medidas lá vêm no nula-defensivo 0.1.0_2 (refazer com o xbps-src); com o _1 ele funciona, mas pode matar um segundo processo à toa.

Gerar de novo:

    xbps-create -A noarch -n nula-tune-0.2_1 -s "Ajustes de memória do NulaOS (zram, nula-oom, sysctl)" \
      -l BSD-2-Clause -m dani -D "nula-defensivo>=0.1.0_1 runit-void>=0 util-linux>=0" \
      -F "/etc/nula-tune.conf /etc/sysctl.d/99-nula-tune.conf" --compression zstd destdir

## Teste (11 dez 2026)

QEMU, 512 MB de RAM, kernel Ubuntu 6.8 + busybox + runit + earlyoom (o mirror do Void estava bloqueado na sessão, então não foi num Void de verdade). `teste/init.sh` é o init usado.

- INSTALL criou os links dos dois serviços; sysctl aplicou os 4 valores.
- zram0 subiu com zstd e 228 MiB; runsv mostrou os dois serviços rodando.
- Um processo comendo memória chegou a ~576 MiB (mais que a RAM) usando o zram; o earlyoom matou ele em 7 s e o sistema seguiu respondendo.
- `sv down nula-zram` rodou o finish e tirou a swap.

Bugs achados e corrigidos no teste: o nome certo é `vm.watermark_scale_factor`; o `swapon -p` do busybox não existe, então o run tenta sem prioridade se falhar.
Falta: instalar com o xbps de verdade num Void (xbps-install + xbps-rindex) e conferir no PC real.
