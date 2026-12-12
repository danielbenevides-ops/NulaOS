# nula-gamer 0.2.0: gamer e leve ao mesmo tempo, sem comando

Pesquisa de 12/12/2026 em três frentes (relatórios completos nesta pasta). Medido = VM de nuvem (Xeon, 4 vCPU, kernel 6.18, sem GPU); nada medido no 4600G nem na RX 580.

## Já aplicado neste branch

- **4 estados sozinhos**: ausente < eco < ativo < jogo. Ausente entra depois de 300 s sem input, sem som e com CPU/GPU calmas (EPP `power`, boost desligado, GPU a 60%); o primeiro toque volta em ~30 ms. Ativo entra com PSI da CPU ≥ 10% ou GPU ≥ 40%, com histerese.
- **Jogo achado pelo comportamento**, não só pelo nome: uso de GPU por processo no fdinfo do DRM. Pega jogo nativo, emulador e Minecraft sem lista.
- **Potência da GPU no jogo em 4 níveis** (55/70/85/100% do limite): jogo leve gasta menos; GPU ≥ 90% volta pro cheio na hora. `nivel_minimo = 3` desliga.
- **Memória por jogo**: o próximo exec já entra no nível que o jogo usou.
- **Modo jogo também mexe na memória**: `vm.watermark_scale_factor=200`, `vm.stat_interval=10`, MGLRU `min_ttl_ms=1000` (menos travada de vários segundos quando a RAM enche).
- Filtro de eventos no kernel (só EXEC/COMM) e pidfd: com ~200 threads/s o daemon acordou 93 vezes contra 15 567 do 0.1.
- Medido: 71/71 testes ponta a ponta, `cargo test` 7/7, 3,5 MB de RAM, 0,08% de um núcleo no eco, troca pro jogo em 22–44 ms.

## Próximos, em ordem (ainda não no código)

1. **RX 580 parada com memória no máximo** em monitor de taxa alta: o driver só baixa a memória com ≥ 450 µs de vblank. `checar` calcular e imprimir um modeline pro niri. Estimado 26,6 W → 6,3 W com a placa parada.
2. **Jogo nas CPUs 0-4,6-10 e o resto do sistema em 5,11**: na simulação, p99 do quadro −45%. Prender só o fundo sem prender o jogo piorou.
3. **timerslack_ns=1 em cada thread do jogo** (atraso ao acordar −24%, medido) e 10 ms nos serviços de fundo no eco (−28% de acordadas com 20 ms).
4. **MADV_COLD/PAGEOUT** em serviço parado há 10 min: +1,15 a 1,3 GB livres com 2 GiB parados (medido).
5. **Pré-carga aprendida** dos pedaços que o jogo leu da última vez: carregamento −30% na simulação.
6. ext4 `commit=60` (26 → 4 escritas/min, medido), C6 conferido pelo `checar`, 2 agetty em vez de 6.
7. No nula-turbo: `DXVK_CONFIG` com `maxFrameLatency = 1` nos competitivos e `WINE_CPU_TOPOLOGY`.

Achado importante: o kernel padrão do Void vem sem `CONFIG_SCHED_CLASS_EXT`, então o `scx_lavd` só sobe com kernel próprio do Nula.

## Falta testar no PC do Dani

`gpu_busy_percent` e o fdinfo do DRM na RX 580, limiares (não calibrados), watts de verdade, e instalar o .xbps num Void.
