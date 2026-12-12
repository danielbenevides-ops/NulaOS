# Roteiro de teste do nula-nuvem (~40 min)

Precisa: o PC com NulaOS, o celular com Moonlight (grátis na loja) e, pra fora
de casa, uma conta grátis no Tailscale (você cria; login com Google ou GitHub).

## 1. Instalar (no PC)

```sh
./xbps-src pkg sunshine && ./xbps-src pkg nula-nuvem
sudo xbps-install -R hostdir/binpkgs nula-nuvem
sudo usermod -aG input "$USER"      # controle e teclado remotos; saia e entre de novo
```

## 2. Em casa, mesma rede

1. `nula-nuvem ligar` → abre https://localhost:47990 e cria usuário e senha.
2. No Moonlight do celular o PC aparece sozinho; toca nele e digita o PIN no painel.
3. Moonlight: 1080p, 60 FPS, HEVC, 20 Mbps, e liga "Mostrar estatísticas".
4. Abre "Área de trabalho" e depois um jogo. Anota na tabela.

Tela preta? Em `~/.config/sunshine/sunshine.conf` troca `capture = kms` por
`capture = portal` e liga de novo.

## 3. Fora de casa

```sh
sudo xbps-install tailscale && sudo ln -s /etc/sv/tailscaled /var/service/
nula-nuvem tunel          # faz login pelo link
nula-nuvem cgnat
```

No celular: instala o Tailscale, entra na mesma conta, **desliga o Wi-Fi**
(4G/5G) e no Moonlight adiciona o PC pelo IP que o `tunel` mostrou.

```sh
nula-nuvem teste <nome-do-celular-no-tailscale>
```

Se o caminho der "relay DERP", tenta ativar IPv6 no roteador e no celular e
mede de novo.

## 4. Windows (jogos com anticheat)

Mesma coisa no Windows: instalador do Sunshine (site oficial) + Tailscale pra
Windows. O Moonlight pareia separado com cada sistema. Não confirmei se o
Vanguard aceita o controle virtual do Sunshine; teclado e mouse devem ir.

## Tabela (preencher)

| Cenário | Caminho | Ping médio | Latência total no overlay | Quadros perdidos | Sensação |
|---|---|---|---|---|---|
| Wi-Fi de casa | | | | | |
| 4G/5G | | | | | |
| Wi-Fi de outro lugar | | | | | |

## Quanto esperar (estimativas, não medido)

- **Em casa:** 10 a 20 ms no total (captura + codificação na RX 580 ~4–8 ms,
  rede 1–5 ms, decodificação no celular 2–8 ms).
- **4G/5G com caminho direto:** mais 20 a 60 ms de rede.
- **Relay DERP:** mais 60 a 120 ms, e engasga.

## Dados móveis e upload

- 1080p60 a 20 Mbps gasta uns **9 GB por hora**; 720p60 a 10 Mbps, uns 4,5 GB.
- O upload da internet de casa precisa aguentar a taxa escolhida (muito plano
  de fibra tem upload menor que o download).
