# Fontes (lidas em 11 e 12 dez 2026)

## Drivers da comunidade
- R-ID, projeto no SourceForge (https://sourceforge.net/projects/r-id/): última atualização em 10 mar 2025, arquivo "WHQL-R-ID-Software-Hybrid-25.3.1-R2" (741,9 MB), com FlexArch, troca de MiniPort e Kernel Toolbox. As notas de versão do blog com AFMF e HyprRX são de dez 2023. Não confirmei como ele assina o driver.
- Página do Amernime no SourceForge: aponta pro mesmo arquivo do R-ID.
- Blog do R-ID no SourceForge: lista de recursos (DXNAVI, FlexArch, perfis de MiniPort, HyprRX, correção do pacote AFMF, Chill/FRTC, correção de FreeSync, menu de ajustes, Mantle, nitidez em segunda GPU, SmartAlloc, patch de BDCode) e a nota "Updated Cross-Link Signature" de 1 dez 2023. Nenhuma menção a modo de teste.
- NimeZ: a última novidade que achei é a 22.7.1, de 2022 (supressão de ruído em placas pré-RDNA).

## AMD oficial
- Notas de versão do Adrenalin pra Polaris/Vega: 26.5.2 (21 mai 2026, correção de travamento no Apex) e 26.12.1 (3 dez 2026, versão 23.19.27.06, correção de escrita no SSD em repouso). Polaris está em modo manutenção desde 2023.
- AFMF exige RX 6000 ou mais nova; RSR exige RX 5000 ou mais nova (PC Gamer, 2022).

- AMD, artigo GPU-KB99: o erro 99 do instalador é pacote sem assinatura válida, e a AMD sugere desligar a verificação de assinatura só temporariamente.
- AMD, FAQ do Curve Optimizer (PDF): só Ryzen 5000 de mesa e Threadripper PRO 5000WX. O 4600G (Renoir) fica de fora.

## Ajustes de registro
- Microsoft, Multimedia Class Scheduler Service (https://learn.microsoft.com/en-us/windows/win32/procthread/multimedia-class-scheduler-service): `SystemResponsiveness` e a chave `Tasks\Games`.
- imribiy/amd-gpu-tweaks, `amd-dwords.bat` (https://github.com/imribiy/amd-gpu-tweaks), atualizado em 27 fev 2026: origem das chaves da placa (ULPS, deep sleep, power gating).
- Fórum TechPowerUp: relatos de que o ajuste de MPO (`OverlayTestMode`) não faz efeito no Windows 11 há cerca de um ano. Por isso ficou de fora.

- Wiki do ReBarUEFI (GitHub, xCuri0/ReBarUEFI): chaves `KMD_EnableReBarForLegacyASIC`, `KMD_RebarControlMode` e `KMD_RebarControlSupport` pra Polaris, e o limite de BAR em placas de 4 GB.

## Geração de quadros e upscaling
- Guia de GPU dupla do Lossless Scaling (sageinfinity, abr 2025): monitor na GPU secundária, "Preferred GPU", cópia de quadros custa de 3 a 5 ms, PCIe 3.0 x4 aguenta 1080p.
- Tom's Hardware (27 jan 2025): teste do LSFG 3 e da latência a mais.
- GameGPU: Vega 8 de notebook segura o LSFG até cerca de 220 fps mostrados (26 nov 2026); teste com Vega 7 (4 jul 2026).
- lsfg-vk 2.0 (7 set 2026) e a documentação em lsfg-vk.dev: variáveis `LSFGVK_*`, Vulkan 1.2, GPU dupla ainda em andamento, precisa do Lossless Scaling comprado na Steam.

## Camadas extras
- CapFrameX, "Game Cache vs. RAM Power, Matisse vs. Renoir" (10 ago 2020): no 4650G a troca entre CCX levou ~46 ns, menos que os ~64 ns do 3950X; 2 CCX com 4 MB de L3 cada.
- DXVK 2.7 (5 jul 2025, notas no GitHub) e GameGPU (5 jul 2025): exige VK_KHR_maintenance5 e deixou de rodar em Polaris e Vega no driver do Windows; no Linux segue com RADV.
- GamingOnLinux (26 jun 2026): DXVK 3.0 exige Vulkan 1.4.
- DSOGaming (13 ago 2023): GTA IV sem engasgo a 60 FPS com DXVK.
- Engadget (14 set 2026): modo MSI não deixa a placa mais rápida; a maioria dos drivers atuais da AMD já liga.
- PCGamingWiki (arquivo "Global Timer Resolution Requests"): o timer por processo desde o Windows 10 2004 e o teto de 64 FPS em alguns jogos; a volta do comportamento antigo só existe no Windows 11.
- GamingOnLinux (14 jul 2025): GE-Proton 10-9 com NTSYNC via `PROTON_USE_NTSYNC=1`, precisa de `/dev/ntsync`. Proton 11.0 da Valve saiu em 7 jul 2026 com NTSYNC (comss.ru, 8 jul 2026).
- Fórum do CachyOS (abr 2025): NTSYNC x fsync em 5 jogos; FPS quase igual, carregamento bem mais rápido no The Last of Us, fsync um pouco melhor no Indiana Jones.

- Microsoft Q&A, "How to Permanently Set Priority Processes Using Registry Editor" (atualizado em 8 jul 2025): chave `Image File Execution Options\NOME.exe\PerfOptions`, valor `CpuPriorityClass` (3 alta, 6 acima, 2 normal, 5 abaixo, 1 baixa).
- Phoronix (18 abr 2024): Igalia mostrou o scx_lavd igual ou melhor que o agendador padrão em FPS médio e 1% low. Wiki do CachyOS (sched-ext): `scx_lavd --performance` é o modo de jogo; Ctrl+C volta ao padrão.

- Tom's Hardware (22 jul 2020): controlador de memória do Renoir; recorde de DDR4-6234 num 4750G.
- Hardwareluxx, "4650G FCLK Overclocking" (jan 2021): um 4650G ligou a DDR4-4266 em 1:1 (FCLK 2133).
- lsfg-vk.dev (lido em 12 dez 2026): duas GPUs ainda em desenvolvimento. GameGPU (15 jul 2026): uma versão modificada do lsfg-vk já faz geração de quadros na segunda GPU no KDE Wayland, ainda com latência alta. Blog do Xaver no Planet KDE (31 jul 2026): o KWin ganhou suporte a linux-dmabuf v6, que corta cópias extras quando o jogo roda numa GPU e a tela está ligada em outra.

## Linux
- Kernel, GPU Power/Thermal Controls (https://docs.kernel.org/gpu/amdgpu/thermal.html): `pp_od_clk_voltage` (comandos `s`, `c`, `r`) e `amdgpu.ppfeaturemask`.
- Mesa 26.3 (9 nov 2026): `VK_AMD_anti_lag` no RADV e melhorias pra GCN antiga. Mesa 26.3.2 saiu em 9 dez 2026.
- Phoronix (6 out 2026): correções de confiabilidade no CTS pra Polaris no 26.3-devel.

## Medições minhas
- Assinatura de pacote de driver: o pacote ViGEmBus assinado pela Microsoft (tirado do pacote vgamepad no PyPI). O hash do INF está no .cat; o hash Authenticode do .sys calculado pelo nula-win bate com o do osslsigncode; com uma linha do INF mudada, ele sai do catálogo.
- Comparação do tempo de compilação de shaders: `bench/comparar.sh` com `bench/radv-compila.c`, na Polaris simulada (`RADV_FORCE_FAMILY=polaris10`) num container sem GPU. 16 pipelines que o treino não viu, 15 repetições de 21 rodadas, mediana.

## Warzone (WARZONE.md)

- Activision, requisitos do Warzone (página datada 03/11/26, lida 12 dez 2026): mínimo RX 470, recomendado RX 6600 XT; TPM 2.0 e Secure Boot obrigatórios; driver AMD recomendado 25.12.1. https://support.activision.com/warzone-2/articles/pc-system-requirements-for-warzone-2
- Blog oficial do Call of Duty, MW4 no PC (set 2026): mínimo RX 470, recomendado RX 6600 XT, FSR Redstone, DLSS 4.5, XeSS 3, driver AMD recomendado 26.7.1. https://www.callofduty.com/blog/2026/09/call-of-duty-modern-warfare-4-pc-trailer-tech-specs-features
- Blog oficial, Temporada 1 do Warzone no MW4 (2 nov 2026): integração em 6 nov 2026. https://www.callofduty.com/blog/2026/11/call-of-duty-modern-warfare-4-warzone-season-1
- PC Gamer (23 out 2026): RTX 3060 Ti em 1440p nativo, 70 FPS no Mínimo, 64 no Equilibrado, 97 com DLSS Qualidade. https://www.pcgamer.com/games/call-of-duty/call-of-duty-modern-warfare-4-actually-runs-pretty-smoothly-with-activisions-recommended-rtx-3060-ti-graphics-card-and-here-are-the-settings-i-use-to-get-the-best-performance-from-it/
- GameGPU (22 ago 2026): beta do MW4 com FSR 4 e geração de quadros FSR no menu. https://en.gamegpu.com/news/igry/beta-modern-warfare-4-poluchila-polnuyu-podderzhku-fsr-4-s-ray-regeneration
- eTeknix e Guru3D: driver Adrenalin 26.10.1 leva o FSR 4.1 pra RX 6000. https://www.guru3d.com/story/amd-adrenalin-26101-adds-fsr-41-support-for-more-radeon-gpus/
- Não lido (limite do serviço de leitura): vídeo "Modern Warfare 4 - RX 580 - All Settings Tested" no YouTube. Não achei teste confiável da RX 580 no MW4 nem do 4600G no Warzone; os números da RX 580 são estimativa.
