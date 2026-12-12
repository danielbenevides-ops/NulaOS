# Perfis prontos por jogo

Quais camadas usar em cada jogo popular de PC fraco. Os números das camadas são os da tabela do `META-50.md`. Se o jogo que você mais joga não está aqui, me fala que eu monto.

Regras que valem pra todos:
- **Jogo online com anti-cheat:** nada de DXVK nem troca de DLL. Afinidade e prioridade podem ser bloqueadas pelo anti-cheat (o `nula-win fixar` avisa).
- **Competitivo:** sem geração de quadros (camada 7). Ela aumenta a latência.
- **Upscaling:** se o jogo tem FSR 2 ou 3 próprio, use ele em vez do FSR 1 do Lossless Scaling ou do gamescope. Fica mais nítido.

| Jogo | API | Anti-cheat e Linux | Camadas | Evitar |
|---|---|---|---|---|
| CS2 | DX11 no Windows, Vulkan no Linux | VAC; roda nativo no Linux | 1, 5, 10, fundo no CCX 1 | geração de quadros |
| Valorant | DX11 | Vanguard; só Windows | 1, 5, 10 | DXVK, `fixar` no próprio jogo |
| League of Legends | DX11 | Vanguard desde 2024; só Windows | 1, 5, 10 | DXVK, `fixar` no próprio jogo |
| Fortnite | DX11, DX12 ou modo Desempenho | Easy Anti-Cheat; só Windows | 1, 5, modo Desempenho do jogo | DXVK |
| Roblox | DX11 | Hyperion; só Windows | 1, 5; geração de quadros (7) só se não for competitivo | DXVK |
| GTA V (história) | DX11 (Legacy) ou DX12 (Enhanced) | BattlEye no online; online não roda no Linux | 1, 2, 3, 6, 7 | DXVK e geração de quadros no online |
| Minecraft Java | OpenGL | nenhum; nativo no Linux | mod Sodium (Fabric), 5, 7 | — |
| Elden Ring | DX12 | Easy Anti-Cheat no online; roda no Proton | 1, 2, 3, 7 (o jogo trava em 60, então x2 dá 120 na tela) | DXVK (é DX12, não se aplica) |
| Cyberpunk 2077 | DX12 | nenhum | 1, 2, 3, FSR do jogo, 7 | — |
| GTA IV e outros DX9 antigos | DX9 | nenhum na versão da Steam | 1, 12 (`nula-win dxvk por`) | — |

No NulaOS, exemplos de opções na Steam:
```
CS2:          nula-turbo --radv --mango %command%
Elden Ring:   nula-turbo --gq 2 --ntsync --radv %command%
Cyberpunk:    nula-turbo --fsr 900 --gq 2 --ntsync --radv %command%
```

Isso é ponto de partida, não medição. O `ROTEIRO-JOGOS.md` diz como conferir no teu PC.
