# nula-gamer 0.3.0: gamer e leve ao mesmo tempo, sem comando

Pesquisa de 12/12/2026 em três frentes (relatórios completos nesta pasta). Medido = VM de nuvem (Xeon, 4 vCPU, kernel 6.18, sem GPU); nada medido no 4600G nem na RX 580.

## Já aplicado neste branch

- **4 estados sozinhos**: ausente < eco < ativo < jogo. Ausente entra depois de 300 s sem input, sem som e com CPU/GPU calmas (EPP `power`, boost desligado, GPU a 60%); o primeiro toque volta em ~30 ms. Ativo entra com PSI da CPU ≥ 10% ou GPU ≥ 40%, com histerese.
- **Jogo achado pelo comportamento**, não só pelo nome: uso de GPU por processo no fdinfo do DRM. Pega jogo nativo, emulador e Minecraft sem lista.
- **Potência da GPU no jogo em 4 níveis** (55/70/85/100% do limite): jogo leve gasta menos; GPU ≥ 90% volta pro cheio na hora. `nivel_minimo = 3` desliga.
- **Memória por jogo**: o próximo exec já entra no nível que o jogo usou.
- **Modo jogo também mexe na memória**: `vm.watermark_scale_factor=200`, `vm.stat_interval=10`, MGLRU `min_ttl_ms=1000` (menos travada de vários segundos quando a RAM enche).
- Filtro de eventos no kernel (só EXEC/COMM) e pidfd: com ~200 threads/s o daemon acordou 93 vezes contra 15 567 do 0.1.
- Medido: 71/71 testes ponta a ponta, `cargo test` 7/7, 3,5 MB de RAM, 0,08% de um núcleo no eco, troca pro jogo em 22–44 ms.

## Rodada 2 (0.3.0), já no código

- **RX 580 parada com memória no máximo**: `nula-gamer checar` lê o EDID de cada tela, calcula o vblank de cada modo e, quando fica abaixo de 450 µs (o driver só baixa a memória com isso), imprime um modeline CVT-RB pronto pro niri (1080p144 → 346,50 MHz). O daemon também avisa uma vez se a memória da GPU ficar 60 s no máximo com a placa parada. Estimado 26,6 W → 6,3 W parada; não medido na placa.
- **Núcleo do barulho**: no jogo, se o resto do sistema gastar ≥ 5% da CPU por 5 s, o jogo vai pra 0-4,6-10 e os programas de fundo do usuário, as workqueues e as interrupções do NVMe/SATA vão pro último núcleo (5,11 no 4600G). Junta sozinho quando a média de 30 s cai abaixo de 3%. Compositor, áudio e Wine nunca são presos. Na simulação da rodada 1, p99 do quadro −45%; no teste, separou com o fundo em 24–27% e juntou 32–33 s depois que a carga parou.
- **Folga de timer**: 1 ns nas threads do jogo; 10 ms nos serviços de fundo fora do jogo (eles acordam juntos), devolvido ao sair.
- **Memória fria**: programa do usuário (ou serviço de fundo) que não gastou CPU em 10 min vai pro fim da fila da memória (MADV_COLD). Ao entrar no ausente, a memória dos serviços de fundo vai pro zram (MADV_PAGEOUT): 52 MB medidos com o syncthing de teste.
- `checar` também avisa se o C6 (Global C-state Control) estiver desligado na BIOS.
- Testes: `teste/teste-rodada2.sh` 36/36 (com swap ligado), `teste/teste.sh` 71/71, `cargo test` 9/9. Binário 626 KB.

## Próximos (ainda não no código)

1. **Pré-carga aprendida** dos pedaços que o jogo leu da última vez: carregamento −30% na simulação.
2. ext4 `commit=60` (26 → 4 escritas/min, medido) e 2 agetty em vez de 6.
3. No nula-turbo: `DXVK_CONFIG` com `maxFrameLatency = 1` nos competitivos e `WINE_CPU_TOPOLOGY` combinando com o núcleo do barulho.

Achado importante: o kernel padrão do Void vem sem `CONFIG_SCHED_CLASS_EXT`, então o `scx_lavd` só sobe com kernel próprio do Nula.

## Falta testar no PC do Dani

`gpu_busy_percent` e o fdinfo do DRM na RX 580, limiares (não calibrados), watts de verdade, o modeline no monitor dele, a separação de núcleos com jogo de verdade e instalar o .xbps num Void.
