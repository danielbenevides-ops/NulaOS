# base-rs: which, gzip, ping e acpid em Rust

Quatro pacotes pequenos do base-system do Void reescritos em Rust, um crate cada, num workspace
só (`Cargo.toml`). Licença BSD-2-Clause. Nada aqui foi testado num Void de verdade ainda.

| pacote | substitui | como ligar | igual ao C? |
|---|---|---|---|
| nula-which | which 2.25 | `NULA_WHICH=1` (põe /usr/lib/nula/which/bin no PATH) | sim, menos `./x` (o GNU expande pro caminho inteiro e nós também; o debianutils imprime `./x`) |
| nula-gzip | gzip 1.15 (gzip, gunzip, zcat) | `NULA_GZIP=1` | saída e mensagens iguais ao GNU 1.12 em todos os testes; só a taxa de compressão muda um pouco |
| nula-ping | iputils ping | instalar troca o `ping` via alternatives (`xbps-alternatives -s iputils` volta) | igual em modo raw e dgram; com `-s 70000` o nosso avisa "Message too long" na hora, o C espera 10 s calado |
| nula-acpid | acpid 2.0.34 + acpi_listen | serviço `nula-acpid` (desligar o `acpid` antes) | igual no teste completo (regras, socket, lockfile, SIGHUP, eventos por proc, netlink e input) |

Escolhas:
- regex POSIX do acpid com `regex-lite` (498 KB em vez de 1,4 MB com o `regex`).
- nula-acpid 0.2.0 (13/12) é compilado com o perfil enxuto (`../perfil/nula-enxuto.sh`): a std é
  recompilada junto, com opt "s" e panic=immediate-abort. O binário caiu de 498 KB pra 158 KB, não
  depende mais da libgcc_s, e o serviço parado usa **1680 KB de RSS contra 2040 KB do acpid em C**
  (PSS 398 contra 404 KB; a 0.1.0 usava 2280/834). Tempo igual (o custo é o fork+exec da ação).
  Os dois testes (FIFO e input) saem iguais à versão anterior e ao C.
- gzip usa o deflate do zlib-rs embutido (sem libz). `-1` usa o nível 2 do zlib-rs, que no
  zlib-rs comprime mais e é rápido; o cabeçalho continua dizendo "mais rápido" como o GNU.
- ping tenta socket ICMP sem privilégio (dgram) e cai pro raw; o pacote dá `cap_net_raw` no
  binário (INSTALL usa setcap, por isso depende de libcap-progs).

Pastas:
- `nula-*/`: código.
- `testes/`: um script por programa que roda o C e o Rust com as mesmas entradas e compara a
  saída (`teste_ping.sh` usa um namespace de rede só com loopback; `lo_up.py` sobe o lo).
  `testes/saidas/` tem as saídas da última rodada.
- `medicoes/`: tamanho, tempo e memória contra o C (`medicoes.txt`).
- `pacote/srcpkgs/`: templates do xbps-src; `pacote/fazer_xbps.sh` monta os .xbps sem xbps-src.
- `pacotes/`: os .xbps (x86_64) e SHA256SUMS.

Compilar com o perfil Nula: `source ../perfil/nula-env.sh && cargo build --release`.
