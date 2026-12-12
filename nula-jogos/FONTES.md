# Fontes (lidas em 11 e 12 dez 2026)

## Drivers da comunidade
- R-ID, projeto no SourceForge (https://sourceforge.net/projects/r-id/): última atualização em 10 mar 2025, arquivo "WHQL-R-ID-Software-Hybrid-25.3.1-R2" (741,9 MB), com FlexArch, troca de MiniPort e Kernel Toolbox. As notas de versão do blog com AFMF e HyprRX são de dez 2023. Não confirmei como ele assina o driver.
- Página do Amernime no SourceForge: aponta pro mesmo arquivo do R-ID.
- NimeZ: a última novidade que achei é a 22.7.1, de 2022 (supressão de ruído em placas pré-RDNA).

## AMD oficial
- Notas de versão do Adrenalin pra Polaris/Vega: 26.5.2 (21 mai 2026, correção de travamento no Apex) e 26.12.1 (3 dez 2026, versão 23.19.27.06, correção de escrita no SSD em repouso). Polaris está em modo manutenção desde 2023.
- AFMF exige RX 6000 ou mais nova; RSR exige RX 5000 ou mais nova (PC Gamer, 2022).

## Ajustes de registro
- Microsoft, Multimedia Class Scheduler Service (https://learn.microsoft.com/en-us/windows/win32/procthread/multimedia-class-scheduler-service): `SystemResponsiveness` e a chave `Tasks\Games`.
- imribiy/amd-gpu-tweaks, `amd-dwords.bat` (https://github.com/imribiy/amd-gpu-tweaks), atualizado em 27 fev 2026: origem das chaves da placa (ULPS, deep sleep, power gating).
- Fórum TechPowerUp: relatos de que o ajuste de MPO (`OverlayTestMode`) não faz efeito no Windows 11 há cerca de um ano. Por isso ficou de fora.

## Linux
- Kernel, GPU Power/Thermal Controls (https://docs.kernel.org/gpu/amdgpu/thermal.html): `pp_od_clk_voltage` (comandos `s`, `c`, `r`) e `amdgpu.ppfeaturemask`.
- Mesa 26.3 (9 nov 2026): `VK_AMD_anti_lag` no RADV e melhorias pra GCN antiga. Mesa 26.3.2 saiu em 9 dez 2026.
- Phoronix (6 out 2026): correções de confiabilidade no CTS pra Polaris no 26.3-devel.

## Medições minhas
- Comparação do tempo de compilação de shaders: `bench/comparar.sh` com `bench/radv-compila.c`, na Polaris simulada (`RADV_FORCE_FAMILY=polaris10`) num container sem GPU. 16 pipelines que o treino não viu, 15 repetições de 21 rodadas, mediana.
