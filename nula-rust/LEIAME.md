# NulaOS: sistema Rust + compilador otimizado (11/12/2026)

Três frentes, cada uma com README próprio:

- `perfil/`: o perfil de compilação Nula (x86-64-v3 + LTO + PGO + BOLT), o driver `nula-build`
  em Rust e o patch pro xbps-src. PGO deu 1,18x no `sort`; BOLT somou até 1,12x em outro caso.
- `xbps/`: as 16 ferramentas do XBPS em Rust compilando, teste ponta a ponta 35/35 (igual ao xbps em C 0.60.7).
- `integra/`: uutils 0.13.0, zlib-rs 0.6.9 e sudo-rs 0.2.16 compilados com o perfil, testados e empacotados em .xbps.
  zlib-rs comprimiu ~2x mais rápido que a zlib do sistema; uutils sort 1,68x mais rápido que o GNU.

Tudo foi testado numa máquina Ubuntu na nuvem (o mirror do Void é bloqueado de lá).
O que falta em cada frente está no fim de cada README.
