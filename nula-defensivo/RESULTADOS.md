# Resultados (Ubuntu 24.04, kernel 6.18, 4 núcleos, 16 GB, sem swap; mediana das repetições)


## Monitores: nula-top x top x htop

| cenário | programa | abrir (ms) | RSS (KiB) | PSS (KiB) | tecla mediana (ms) | tecla p95 (ms) | tecla máx (ms) |
|---|---|---|---|---|---|---|---|
| sem carga | nula-top | 3.38 | 1222.0 | 1215.0 | 0.3 | 0.44 | 0.58 |
| sem carga | nula-top --sem-defesa | 2.47 | 596.0 | 592.0 | 0.34 | 0.45 | 0.54 |
| sem carga | top | 210.66 | 5654.0 | 3769.5 | 0.34 | 0.42 | 0.49 |
| sem carga | htop | 90.33 | 4616.0 | 2457.0 | 0.59 | 2.96 | 3.83 |
| cache frio | nula-top | 3.48 | 1222.0 | 1215.0 | 0.35 | 0.51 | 1.19 |
| cache frio | nula-top --sem-defesa | 3.82 | 562.0 | 558.0 | 0.32 | 0.44 | 0.54 |
| cache frio | top | 214.0 | 5648.0 | 3728.5 | 0.3 | 0.39 | 0.64 |
| cache frio | htop | 93.75 | 4552.0 | 2421.5 | 0.54 | 3.12 | 4.5 |
| CPU 8 threads em 4 nucleos | nula-top | 10.31 | 1226.0 | 1218.0 | 0.15 | 0.22 | 2.26 |
| CPU 8 threads em 4 nucleos | nula-top --sem-defesa | 9.6 | 630.0 | 626.0 | 0.15 | 0.2 | 0.23 |
| CPU 8 threads em 4 nucleos | top | 220.58 | 5632.0 | 3612.5 | 1.67 | 2.17 | 2.44 |
| CPU 8 threads em 4 nucleos | htop | 102.44 | 4492.0 | 2209.5 | 0.28 | 3.69 | 6.03 |
| CPU 8 + memoria ~12,5 GB (limite 13,4 GiB) | nula-top | 14.18 | 1228.0 | 1220.0 | 0.15 | 0.23 | 0.26 |
| CPU 8 + memoria ~12,5 GB (limite 13,4 GiB) | nula-top --sem-defesa | 14.89 | 628.0 | 624.0 | 0.14 | 0.19 | 0.26 |
| CPU 8 + memoria ~12,5 GB (limite 13,4 GiB) | top | 216.66 | 5676.0 | 3620.0 | 1.75 | 2.29 | 2.79 |
| CPU 8 + memoria ~12,5 GB (limite 13,4 GiB) | htop | 102.72 | 4658.0 | 2330.0 | 0.3 | 4.2 | 5.12 |
| aperto de memoria: CPU 8 + ~13,4 GB (perto do limite, despeja cache) | nula-top | 17.04 | 1226.0 | 1218.0 | 0.15 | 0.64 | 5.75 |
| aperto de memoria: CPU 8 + ~13,4 GB (perto do limite, despeja cache) | nula-top --sem-defesa | 10.41 | 552.0 | 548.0 | 0.16 | 0.89 | 280.76 |
| aperto de memoria: CPU 8 + ~13,4 GB (perto do limite, despeja cache) | top | 225.49 | 5640.0 | 3686.0 | 1.88 | 2.45 | 7.25 |
| aperto de memoria: CPU 8 + ~13,4 GB (perto do limite, despeja cache) | htop | 105.97 | 4482.0 | 2162.0 | 0.31 | 4.51 | 14.2 |

## Consoles: nula-sos x bash (comando ps)

| cenário | programa | abrir (ms) | RSS (KiB) | PSS (KiB) | ps mediana (ms) | ps p95 (ms) | ps máx (ms) |
|---|---|---|---|---|---|---|---|
| sem carga | nula-sos (ps) | 1.52 | 916.0 | 909.0 | 1.24 | 1.6 | 2.19 |
| sem carga | nula-sos --sem-defesa (ps) | 1.42 | 524.0 | 520.0 | 1.31 | 1.62 | 2.23 |
| sem carga | bash (ps | head) | 4.36 | 4248.0 | 1501.0 | 7.98 | 9.65 | 10.2 |
| cache frio | nula-sos (ps) | 2.89 | 916.0 | 909.0 | 1.34 | 1.69 | 2.6 |
| cache frio | nula-sos --sem-defesa (ps) | 2.97 | 494.0 | 490.0 | 1.27 | 1.5 | 1.75 |
| cache frio | bash (ps | head) | 8.04 | 4186.0 | 1471.5 | 7.39 | 9.12 | 11.12 |
| CPU 8 threads em 4 nucleos | nula-sos (ps) | 9.61 | 914.0 | 906.0 | 0.96 | 1.04 | 1.67 |
| CPU 8 threads em 4 nucleos | nula-sos --sem-defesa (ps) | 7.87 | 524.0 | 520.0 | 0.92 | 1.22 | 2.8 |
| CPU 8 threads em 4 nucleos | bash (ps | head) | 12.22 | 4216.0 | 1437.0 | 8.59 | 15.38 | 16.28 |
| CPU 8 + memoria ~12,5 GB (limite 13,4 GiB) | nula-sos (ps) | 13.71 | 912.0 | 904.0 | 1.02 | 1.2 | 1.29 |
| CPU 8 + memoria ~12,5 GB (limite 13,4 GiB) | nula-sos --sem-defesa (ps) | 12.39 | 524.0 | 520.0 | 0.99 | 1.31 | 2.69 |
| CPU 8 + memoria ~12,5 GB (limite 13,4 GiB) | bash (ps | head) | 16.54 | 4212.0 | 1419.0 | 10.09 | 14.45 | 16.99 |
| aperto de memoria: CPU 8 + ~13,4 GB (perto do limite, despeja cache) | nula-sos (ps) | 6.7 | 916.0 | 908.0 | 0.99 | 2.54 | 4.63 |
| aperto de memoria: CPU 8 + ~13,4 GB (perto do limite, despeja cache) | nula-sos --sem-defesa (ps) | 12.71 | 518.0 | 514.0 | 0.98 | 1.25 | 2.58 |
| aperto de memoria: CPU 8 + ~13,4 GB (perto do limite, despeja cache) | bash (ps | head) | 17.48 | 4056.0 | 1355.0 | 10.18 | 15.33 | 20.11 |

## Matador de OOM: nula-oom x earlyoom (limite 20% de RAM livre)

Reação = do primeiro instante abaixo de 20% até o comilão morrer e devolver a memória.

| carga | comilão (MiB/s) | matador | RSS (KiB) | PSS (KiB) | reação mediana (ms) | reação máx (ms) | escapou |
|---|---|---|---|---|---|---|---|
| sem carga | max | nula-oom --sem-defesa | 448 | 448 | 223.8 | 235.3 | 0/3 |
| sem carga | max | earlyoom | 1916 | 353 | 378.5 | 439.9 | 0/3 |
| sem carga | max | earlyoom -p | 1916 | 353 | 412.0 | 418.0 | 0/3 |
| sem carga | 2000 | nula-oom --sem-defesa | 448 | 448 | 211.0 | 237.4 | 0/3 |
| sem carga | 2000 | earlyoom | 1916 | 353 | 429.2 | 436.5 | 0/3 |
| sem carga | 2000 | earlyoom -p | 1916 | 349 | 398.0 | 423.3 | 0/3 |
| cpu 8x | max | nula-oom --sem-defesa | 448 | 448 | 462.3 | 465.0 | 0/3 |
| cpu 8x | max | earlyoom | 1912 | 349 | 848.1 | 913.3 | 0/3 |
| cpu 8x | max | earlyoom -p | 1916 | 349 | 782.8 | 823.4 | 0/3 |
| cpu 8x | 2000 | nula-oom --sem-defesa | 448 | 448 | 471.1 | 481.4 | 0/3 |
| cpu 8x | 2000 | earlyoom | 1916 | 349 | 836.1 | 938.5 | 0/3 |
| cpu 8x | 2000 | earlyoom -p | 1916 | 349 | 749.6 | 834.5 | 0/3 |
| sem carga | max | nula-oom | 836 | 829 | 225.3 | 351.2 | 0/3 |
| sem carga | 2000 | nula-oom | 836 | 829 | 246.3 | 275.9 | 0/3 |
| cpu 8x | max | nula-oom | 836 | 829 | 296.7 | 334.1 | 0/3 |
| cpu 8x | 2000 | nula-oom | 836 | 829 | 318.6 | 779.9 | 0/3 |

## Tela de bloqueio: nula-trava x swaylock (sway sem tela, 5 repetições)

Travar = até o `-f` voltar com a tela já travada. Destravar = quanto o processo ainda leva depois que o wtype termina de digitar a senha e o Enter (0 = já tinha saído). RAM sem framebuffer = PSS menos a imagem da tela (memória compartilhada com o compositor, igual pra todos). Travada = páginas presas na RAM (mlock).

| cenário | programa | travar (ms) | travar máx (ms) | destravar após Enter (ms) | digitar+destravar (ms) | RSS (KiB) | PSS sem framebuffer (KiB) | travada (KiB) |
|---|---|---|---|---|---|---|---|---|
| sem carga | nula-trava | 8.3 | 17.2 | 25.4 | 491.6 | 15156 | 4728 | 4727 |
| sem carga | nula-trava --sem-defesa | 9.1 | 16.4 | 25.0 | 491.9 | 10844 | 1014 | 8 |
| sem carga | swaylock | 16.6 | 32.7 | 22.3 | 488.7 | 11632 | 1548 | 0 |
| CPU 8 threads em 4 nucleos | nula-trava | 39.6 | 64.2 | 7.9 | 519.0 | 15156 | 4395 | 4394 |
| CPU 8 threads em 4 nucleos | nula-trava --sem-defesa | 35.7 | 38.9 | 32.5 | 517.3 | 10852 | 890 | 8 |
| CPU 8 threads em 4 nucleos | swaylock | 64.2 | 68.0 | 100.8 | 585.0 | 11628 | 1498 | 0 |
| aperto de memoria: CPU 8 + ~13,4 GB | nula-trava | 45.9 | 81.0 | 35.9 | 555.6 | 15152 | 4407 | 4406 |
| aperto de memoria: CPU 8 + ~13,4 GB | nula-trava --sem-defesa | 75.9 | 80.2 | 22.6 | 546.8 | 10668 | 738 | 8 |
| aperto de memoria: CPU 8 + ~13,4 GB | swaylock | 88.0 | 118.6 | 143.6 | 663.6 | 11604 | 1483 | 0 |

## Agente de senha: nula-senha x pkttyagent (pkexec /bin/true, 10 repetições)

Janela = do pkexec começar até o pedido de senha aparecer (nula-senha: quadro mostrado pelo compositor; pkttyagent: "Password:" no terminal). Confirmar = do fim da digitação até o pkexec sair com sucesso (inclui o PAM do polkit, igual pra todos). No nula-senha o confirmar se divide em PAM (Enter até o ajudante dizer SUCCESS; é o hash da senha) e polkit (dali até o pkexec sair). Antes de dar sessão própria (autogroup) ao agente e ao ajudante, com CPU 8 o confirmar dava 142 ms (PAM 117 ms): o hash dividia a CPU com a carga da mesma sessão. O pkttyagent pergunta antes com qual usuário entrar; o nula-senha escolhe você sozinho. polkit-gnome parado: 16280 KiB RSS / 10043 KiB PSS (a janela GTK não abriu no sway sem tela, então ficou sem tempo).

| cenário | programa | janela (ms) | janela máx (ms) | confirmar (ms) | confirmar máx (ms) | PAM (ms) | polkit (ms) | RSS (KiB) | PSS (KiB) | falhas |
|---|---|---|---|---|---|---|---|---|---|---|
| sem carga | nula-senha | 35.5 | 41.0 | 40.5 | 47.3 | 38.0 | 6.7 | 4616 | 2371 | 0 |
| sem carga | nula-senha --sem-defesa | 34.0 | 37.1 | 39.2 | 42.8 | 39.0 | 5.6 | 2752 | 1000 | 0 |
| sem carga | pkttyagent (texto) | 13.5 | 15.0 | 42.9 | 46.4 | — | — | 6892 | 3807 | 0 |
| CPU 8 threads em 4 nucleos | nula-senha | 72.2 | 80.0 | 58.4 | 76.7 | 45.8 | 17.6 | 4616 | 1899 | 0 |
| CPU 8 threads em 4 nucleos | nula-senha --sem-defesa | 68.5 | 74.4 | 68.3 | 88.0 | 46.3 | 29.2 | 2704 | 791 | 0 |
| CPU 8 threads em 4 nucleos | pkttyagent (texto) | 40.0 | 47.5 | 63.7 | 76.5 | — | — | 6896 | 3623 | 0 |
| aperto de memoria: CPU 8 + ~13,4 GB | nula-senha | 85.4 | 115.1 | 73.9 | 93.5 | 45.2 | 34.6 | 4612 | 2132 | 0 |
| aperto de memoria: CPU 8 + ~13,4 GB | nula-senha --sem-defesa | 93.4 | 124.4 | 68.9 | 98.8 | 46.4 | 29.3 | 2072 | 310 | 0 |
| aperto de memoria: CPU 8 + ~13,4 GB | pkttyagent (texto) | 62.0 | 101.6 | 70.4 | 98.8 | — | — | 3396 | 1358 | 0 |

## Atalhos globais: nula-atalhos x sxhkd (Super+Return, 50 vezes)

Latência = da tecla injetada até o comando do atalho rodar (o comando grava o relógio). nula-atalhos lê eventos evdev de um FIFO (a VM não tem /dev/input) e roda o comando direto; sxhkd recebe do Xvfb via XTest e roda por `sh -c`. O sxhkd só funciona no X: no Wayland (niri) ele nem é opção.

| cenário | programa | mediana (ms) | p95 (ms) | máx (ms) | disparou | RSS (KiB) | PSS (KiB) |
|---|---|---|---|---|---|---|---|
| sem carga | nula-atalhos | 1.29 | 2.092 | 4.461 | 50 | 792 | 785 |
| sem carga | nula-atalhos --sem-defesa | 1.394 | 2.132 | 2.852 | 50 | 504 | 504 |
| sem carga | sxhkd (X11, via sh -c) | 3.029 | 3.948 | 4.711 | 50 | 2296 | 628 |
| CPU 8 threads em 4 nucleos | nula-atalhos | 3.362 | 4.775 | 6.638 | 50 | 792 | 784 |
| CPU 8 threads em 4 nucleos | nula-atalhos --sem-defesa | 8.742 | 8.814 | 12.165 | 50 | 448 | 448 |
| CPU 8 threads em 4 nucleos | sxhkd (X11, via sh -c) | 15.668 | 17.717 | 22.243 | 50 | 2332 | 609 |
| aperto de memoria: CPU 8 + ~13,4 GB | nula-atalhos | 2.415 | 4.781 | 7.048 | 50 | 788 | 780 |
| aperto de memoria: CPU 8 + ~13,4 GB | nula-atalhos --sem-defesa | 8.759 | 10.481 | 22.698 | 50 | 68 | 68 |
| aperto de memoria: CPU 8 + ~13,4 GB | sxhkd (X11, via sh -c) | 14.27 | 20.843 | 39.441 | 50 | 1952 | 373 |
