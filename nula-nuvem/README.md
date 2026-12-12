# nula-nuvem — cloud gaming grátis com o teu próprio PC

A "nuvem" é o teu PC (Ryzen 5 4600G + RX 580). Ele roda o jogo e manda a tela
pro celular, tablet ou outro PC. Tudo é software livre e grátis:

- **Sunshine** (servidor): captura a tela direto do kernel (KMS) e codifica na
  RX 580 por VA-API, em H.264 ou HEVC. Quase não gasta CPU.
- **Moonlight** (cliente): Android, iPhone, Windows, Linux, Mac, TV.
- **Tailscale** (túnel WireGuard): pra jogar fora de casa sem abrir porta no
  roteador. Plano Personal grátis: até 6 usuários e aparelhos ilimitados, só
  uso não comercial.

## Por que não uma nuvem de verdade

Conferido nos termos e páginas atuais (dez/2026):

| Opção | Grátis? | Serve pra jogar teus jogos? | Veredito |
|---|---|---|---|
| Google Colab (grátis) | sim | não: o FAQ proíbe "remote desktops" e SSH no plano sem créditos, e proíbe "media serving" em todos | descartado |
| Kaggle Notebooks | sim | não consegui ler os termos completos (a página só abre com JavaScript); é feito pra ciência de dados, sem tela, sem Windows | descartado por precaução |
| Oracle Cloud Always Free | sim | não tem GPU (só CPU AMD 1/8 e ARM Ampere) | descartado |
| GeForce NOW (grátis) | sim | serviço pronto: jogos compatíveis que você tem na Steam/Epic e free-to-play; fila, anúncio de até 2 min, sessão de 1 h no Brasil (dado de 2021) | bom complemento |
| Xbox Cloud Gaming grátis com anúncio | em lançamento | serviço pronto: alguns jogos teus e free-to-play, sessões de ~30 min; não achei confirmação pro Brasil | ver depois |
| **Teu PC + Sunshine + Tailscale** | **sim** | **qualquer jogo teu, sem fila e sem limite de tempo** | **recomendado** |

## CGNAT (comum no Brasil)

Com CGNAT a operadora divide um IPv4 entre vários clientes, então abrir porta
no roteador não funciona. Três saídas, em ordem:

1. **IPv6**: se a casa e o celular têm IPv6 global, o Tailscale liga direto por
   IPv6 e o CGNAT nem entra no caminho. Uns 60% dos brasileiros têm IPv6
   habilitado (NIC.br). `nula-nuvem cgnat` mostra se o teu tem.
2. **Tailscale furando o NAT**: na maioria das vezes ele acha caminho direto
   mesmo com CGNAT de um lado.
3. **Relay DERP** (o último recurso do Tailscale): passa por São Paulo e por
   TCP. Funciona, mas a latência dobra e o jogo engasga. `nula-nuvem teste`
   avisa quando cair nele.

Também dá pra pedir IPv4 público dinâmico pra operadora (algumas fazem de graça).

## Uso

```sh
nula-nuvem ligar          # liga o Sunshine; painel em https://localhost:47990
nula-nuvem tunel          # liga o Tailscale
nula-nuvem cgnat          # tua internet tem CGNAT? tem IPv6?
nula-nuvem teste celular  # 20 pings pelo túnel: caminho, média, jitter, veredito
nula-nuvem estado
```

Portas do Sunshine (só pra rede de casa e pro túnel, nunca abrir na internet):
TCP 47984, 47989, 47990, 48010 e UDP 47998, 47999, 48000, 48002, 48010.

## Arquivos

- `srcpkgs/sunshine/` — o Void não tem Sunshine; este template compila a versão
  estável v2026.914.233613. Tudo que usa rede (git, FFmpeg, Boost 1.89, npm)
  fica no `do_fetch`; o resto compila sem internet.
- `srcpkgs/nula-nuvem/` — o script e a config padrão do Nula.
- `files/sunshine.conf` — KMS + VA-API na RX 580, sem UPnP, painel só na rede
  de casa e no Tailscale.
- `teste/teste-nula-nuvem.sh` — 23 testes do script com comandos falsos.
- `teste/compilar-sunshine-offline.sh` — a compilação sem rede usada pra validar.
- `ROTEIRO-TESTE.md` — o que testar no teu PC e no celular.

## O que já foi testado (nuvem, Ubuntu 24.04, sem GPU)

- Sunshine compilado com os flags do template **sem rede nenhuma**
  (`unshare -n`): 293 passos, binário de 26 MB depois do strip, painel web incluso.
- Rodando com captura X11 + codificador por software num Xvfb: `/serverinfo`
  respondeu 200 e o painel respondeu (redireciona pro login).
- Script `nula-nuvem`: 23/23 testes no dash e no bash, shellcheck limpo.

Falta: compilar no xbps-src do Void, captura KMS e VA-API na RX 580, e stream
de verdade até o celular.
