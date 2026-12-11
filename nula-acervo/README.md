# Acervo — o "AUR" do NulaOS

O Acervo é um repositório git de **templates xbps-src mantidos por usuários**
(`srcpkgs/<nome>/template`, o mesmo formato do void-packages) e o `acervo` é o
ajudante em Rust que faz o papel do yay/paru: busca, mostra o template e o diff,
compila no chroot do xbps-src (com o perfil Nula) e instala com o `xbps-install`.

Nada é binário de terceiro: o usuário sempre lê a receita antes de compilar, e a
compilação nunca roda como root.

## Comandos

| comando | atalho estilo yay | o que faz |
|---|---|---|
| `acervo sincronizar` | | baixa/atualiza o clone do Acervo |
| `acervo buscar <termos>` | `-Ss` | procura no nome e na descrição |
| `acervo info <nome>` | `-Si` | campos do template e versão instalada |
| `acervo ver <nome>` | `-G` | mostra o template inteiro (e INSTALL/REMOVE) |
| `acervo instalar <nomes>` | `-S` | revisa, compila e instala |
| `acervo atualizar` | `-Syu` | sincroniza e atualiza o que veio do Acervo, mostrando só o diff |
| `acervo remover <nomes>` | `-R` | remove pelo `xbps-remove` |
| `acervo lista` | `-Qm` | o que foi instalado pelo Acervo, com o commit revisado |
| `acervo verificar <pasta>` | | o mesmo lint que o CI do Acervo roda |
| `acervo aur <nome ou pasta>` | | converte um PKGBUILD do AUR num template pra revisar |
| `acervo preparar` | | clona o void-packages, aplica o perfil Nula e faz o bootstrap |

Opções de `instalar`: `--sim` (não pergunta, mas ainda roda o lint),
`--sobrescrever` (deixa um pacote do Acervo trocar um do Void oficial),
`--so-compilar` (gera o .xbps em `hostdir/binpkgs/acervo` e para).

## Como a confiança funciona

1. **Revisão antes de compilar.** Na primeira instalação o `acervo` mostra o
   template inteiro (e os scripts INSTALL/REMOVE, que rodam como root) e pergunta.
   Ele guarda o commit que você aprovou em `~/.local/state/acervo/instalados`.
2. **Na atualização só o diff.** Ele mostra `git diff <commit aprovado>..<novo> -- srcpkgs/<nome>`,
   então você lê só o que mudou desde a última vez que leu.
3. **Lint automático** (`acervo verificar`), sem executar o template (é lido
   como texto, nada de bash):
   - **bloqueia:** `curl … | sh`, `sudo`/`doas`, `rm -rf /`, distfiles sem checksum
     ou com checksum que não é sha256, http sem s, nome do pacote diferente da pasta,
     sobra de `REVISAR` da conversão;
   - **avisa:** rede durante o build (`git clone`, `curl`, `wget`), `eval`/`base64 -d`,
     setuid, escrita fora do `$DESTDIR`, `systemctl`, e existência de INSTALL/REMOVE.
4. **Compila como usuário.** `acervo instalar` se recusa a rodar como root; o
   xbps-src compila no chroot dele, sem rede depois de baixar os fontes. Só o passo
   final (`xbps-install`) pede root, via `sudo`/`doas` (`elevar=` no conf).
5. **Não troca pacote oficial.** Se um nome do Acervo já existe no Void, ele recusa
   sem `--sobrescrever`.
6. **Ponto de volta antes de instalar.** Se o `volta` (pasta `nula-volta`) estiver
   instalado e a raiz for btrfs, ele tira um ponto antes do `xbps-install`.

Como enviar e revisar pacotes: [ENVIAR.md](ENVIAR.md) e [REVISAR.md](REVISAR.md).
Um modelo do repositório do Acervo, com CI, está em [repo-modelo/](repo-modelo).

## Conversão do AUR (`acervo aur`)

Lê o `.SRCINFO` (ou as atribuições simples do PKGBUILD, sem executar nada) e gera
um template com as linhas duvidosas marcadas `REVISAR`, que o lint reprova até
alguém resolver. Ele faz:

- nomes do Arch pros do Void (tabela com 116 nomes; `lib*` vira `-devel` no
  makedepends e sai do depends, porque o xbps acha as libs pelo shlibs);
- `git+…#tag=` do GitHub vira tarball do release; `-git` sem versão fixa é bloqueado
  (não dá pra revisar algo que muda a cada build);
- `build_style` pelo jeito do PKGBUILD (cargo, meson, cmake, configure, go, python, make);
- `$pkgdir` → `${DESTDIR}`, `target/release` → `target/${RUST_TARGET}/release`,
  licença → `vlicense`, `.service` do systemd → serviço runit (`files/<svc>/run` + `vsv`),
  patches locais → `patches/`;
- confere no void-packages se o pacote já existe no Void (sem diferenciar maiúsculas:
  o AUR chama de `lact`, o Void de `LACT`) e se cada dependência existe lá.

**Limites (de propósito):** o checksum precisa vir do `xgensum` (o AUR usa
b2sums/sha512 e o xbps quer sha256 do arquivo); scripts `.install` não são
convertidos (chamam systemctl e outras coisas do Arch); pacotes `-bin` passam,
mas são binários de terceiros e o revisor deve preferir compilar do fonte;
funções com lógica do Arch (`arch-meson`, splits de pacote) ficam pra pessoa.

Testado em 6 PKGBUILDs reais (cópias do mirror oficial do AUR no GitHub):

| pacote | estilo | resultado |
|---|---|---|
| lact | cargo | convertido; avisou que já existe no Void como `LACT` |
| protonplus | meson | convertido; já existe no Void |
| corectrl | cmake | convertido; já existe no Void |
| mangojuice | meson | convertido; só faltou o checksum (exemplo em `repo-modelo/`) |
| heroic-games-launcher-bin | binário | convertido, com aviso de binário |
| yay | make | convertido, `do_install` traduzido pra revisar |

## Medições (VM de nuvem, 4 núcleos)

- binário `acervo`: **547 KiB**, zero dependências de crates;
- `acervo buscar` em 2000 templates: **19,5 ms**, pico de **3,7 MiB** de RAM;
- nenhum processo fica rodando: não há daemon nem serviço.

## Testes

- `cargo test`: 9/9 (parser de template, comparação de versão, lint, conversor).
- `teste/acervo-e2e.sh <pasta dos xbps-*> <acervo>`: **21/21**, rodando como
  usuário comum, com um repositório Acervo de teste, um xbps-src falso
  (`teste/xbps-src-falso`, que gera .xbps de verdade com o `xbps-create` em Rust)
  e o `xbps-install` em Rust instalando numa raiz descartável. Cobre busca,
  info, revisão, compilação de dependência do próprio Acervo, instalação,
  atualização só com o diff e reprovação de template perigoso. A recusa de
  rodar como root foi conferida à mão.

**Ainda não testado num Void de verdade:** o mirror do Void e o download de
tarballs do GitHub são bloqueados na nuvem onde isso foi feito. O `preparar` e a
compilação real pelo xbps-src precisam rodar no Void (ex.: a sessão de testes do
NulaOS em chroot Void).
