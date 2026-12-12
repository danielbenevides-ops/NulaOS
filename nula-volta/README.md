# volta — pontos de volta do NulaOS

Antes de cada `xbps-install` (e de cada `acervo instalar`) o NulaOS tira um
**ponto de volta**: um snapshot btrfs da raiz. Se uma atualização quebrar o
driver da placa, o Mesa ou o boot, `volta voltar <N>` e reiniciar deixa o sistema
como estava, em segundos.

```
volta listar              # pontos, com data e o que ia ser instalado
volta mudou 3             # pacotes que mudaram desde o ponto 3
volta ultimo              # o último ponto numa linha (pro gancho do nula-guarda)
volta voltar 3            # troca a raiz pelo ponto 3; vale depois de reiniciar
volta criar "antes de mexer no kernel"   # ponto manual (nunca é apagado sozinho)
volta limpar              # apaga automáticos além do limite e raízes antigas
```

## Por que esse e não Flatpak, Distrobox ou Nix

O pedido era algo que economize recurso e ajude em jogo. Comparando:

- **Flatpak** traz runtimes inteiros ao lado do sistema; num caso real, tirar
  os runtimes liberou cerca de 4,1 GB ([discussão no Fedora](https://discussion.fedoraproject.org/t/flatpak-runtime-platforms-purposes-sizes-updates/201902)).
  O Void já tem Steam, Mesa e drivers nativos, então isso seria peso a mais.
- **Distrobox** roda outra distro num contêiner: útil, mas é uma segunda
  base inteira no disco, e quem precisa de pacote do Arch agora tem o Acervo.
- **Nix** dá rollback, mas é outro gerenciador inteiro, com outra loja em `/nix`.
- **Pontos de volta no btrfs** custam quase nada e protegem exatamente o que mais
  quebra num PC de jogo (driver, Mesa, kernel). Medido aqui, numa raiz de teste de
  4,6 GB com 100 846 arquivos:

| | cópia completa (estilo rsync/Timeshift) | ponto de volta (btrfs) |
|---|---|---|
| tempo | 42,4 s | 3 a 11 ms (853 ms logo depois de copiar 4,6 GB, porque o kernel grava o que estava pendente antes) |
| disco | ~2,4 GB (zstd) | quase nada; só o que mudar depois |
| RAM | — | pico de 11,5 MiB, e só enquanto roda |
| processos parados | — | nenhum (não é daemon) |

Voltar levou 6 a 9 ms (mais um reboot). Já existe algo parecido pro Void
([snapxi](https://github.com/abdeoliveira/snapxi), em shell); este é em Rust,
sem btrfs-progs, e ligado ao `xbps-install` do NulaOS.

## Como funciona

Layout no topo do btrfs (subvolid 5):

```
@            raiz atual (montada como /, ex.: subvol=@ no fstab)
@volta/1/raiz   snapshot só leitura
@volta/1/info   data, tipo (manual/auto), descrição, versão do xbps de cada pacote
@.antes-<data>  raiz antiga guardada depois de um `voltar` (o `limpar` apaga)
```

- **Ponto:** `ioctl BTRFS_IOC_SNAP_CREATE_V2` direto, sem btrfs-progs.
- **Voltar:** renomeia `@` pra `@.antes-<data>` e cria um snapshot gravável do
  ponto como `@`. Como o fstab monta `subvol=@`, o próximo boot já sobe no ponto.
- **Gancho:** o `xbps-install` em Rust do NulaOS roda tudo que estiver em
  `/usr/libexec/xbps-ganchos/antes/` antes de mexer nos arquivos, com
  `XBPS_GANCHO_RAIZ` e `XBPS_GANCHO_PACOTES`. O gancho `10-volta` chama
  `volta auto`. Se a raiz não é btrfs, ele sai quieto; se falhar, só avisa e a
  instalação segue. `NULA_VOLTA=0 xbps-install …` desliga uma vez.
  Ganchos só rodam com `-r /` (ou com `XBPS_GANCHOS=1`), pra não tirar ponto ao
  montar uma imagem.
- **Limpeza:** guarda os últimos `manter=8` automáticos; manuais ficam.

## Limites

- Precisa da raiz em btrfs com a raiz num subvolume (`@`); o instalador do
  NulaOS tem que criar esse layout.
- `/boot` na partição EFI não volta junto. Se o kernel mudou, o kernel antigo
  tem que continuar instalado (o Void mantém por padrão até o `vkpurge`).
- Ainda não há entradas no GRUB pra subir direto num ponto (só `volta voltar`
  de dentro do sistema, ou de um pendrive com `--dispositivo`).
- `/home` não entra nos pontos (é o lugar dos jogos e saves, grande e pessoal).

## Testes

`teste/volta-teste.sh <pasta dos xbps-*> <repo com ola-nula>` (como root, num
btrfs em arquivo de loop com uma cópia de /usr e /etc): **14/14**. Cobre ponto
manual, gancho do `xbps-install` criando o ponto antes de instalar, `NULA_VOLTA=0`,
`mudou`, estragar o sistema (apagar `/usr/bin`, reescrever 1,7 GiB de bibliotecas),
`voltar`, raiz nova gravável, raiz antiga guardada e limpa, limite de automáticos
e raiz que não é btrfs.

**Ainda não testado num Void de verdade nem com boot real.**
