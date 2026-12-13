# pci-rs: lspci em Rust

O `lspci` do pciutils 3.14 reescrito em Rust (crate `nula-lspci`), incluindo a decodificação
de todas as capabilities (PCI, PCIe estendidas, CXL, VPD, específicas de fabricante).
Licença GPL-2.0-or-later, a mesma do pciutils, porque é uma tradução do código dele.
Nada aqui foi testado num Void de verdade ainda.

| pacote | substitui | como ligar | igual ao C? |
|---|---|---|---|
| nula-lspci | lspci (pciutils 3.14) | `NULA_LSPCI=1` (põe /usr/lib/nula/pciutils/bin no PATH) | igual ao 3.10 em todos os modos da máquina; nos dumps, só difere no que o 3.14 decodifica a mais |

Ganhos (medicoes/medicoes.txt): 1,2x a 1,4x mais rápido, pico de memória 0,7 a 1,7 MB menor,
um binário só (724 KB) no lugar de lspci + libpci + libkmod + libz + libudev.

Revisão 0.1.0_2 (13/12): compilado com o perfil enxuto (`../perfil/nula-enxuto.sh`, com opt 3):
std recompilada, panic=immediate-abort, sem libgcc_s. Binário 725 → 437 KB, pico de RAM 600-700 KB
menor (lspci -n: 2436 → 1864 KB; o C usa 4168), tempo igual ou um pouco melhor. Testes iguais.

Escolhas e diferenças:
- só o lspci; setpci e update-pciids continuam os do C.
- acesso pelo sysfs, /proc/bus/pci e dump (`-F`). Sem acesso direto a porta de I/O (intel-conf1/2)
  e sem `-H`; quem precisar usa o lspci do C.
- sem consulta de nomes por DNS (`-q`/`-Q`).
- `-k` lê os aliases de módulo direto de /lib/modules/VERSÃO/modules.alias (sem libkmod).
- nomes vêm de /usr/share/hwdata/pci.ids.gz e, se não existir, de pci.ids (como o C); gz lido
  com flate2 + zlib-rs.

Pastas:
- `nula-lspci/`: código (um módulo por arquivo do C: caps.rs = ls-caps.c, ecaps.rs = ls-ecaps.c...).
- `testes/compara.sh`: roda o C e o Rust nos 27 modos da máquina e nos dumps; no Void:
  `bash testes/compara.sh /usr/bin/lspci /usr/lib/nula/pciutils/bin/lspci`
- `testes/fuzz.sh` + `gen_fuzz.py`: dumps aleatórios pra achar pane; `tokcheck.py` confere que
  rótulo novo existe no fonte do 3.14. `testes/dumps/`: dumps de teste do pciutils 3.14.
- `medicoes/`, `pacote/` (template e fazer_xbps.sh), `pacotes/` (.xbps x86_64 e SHA256SUMS).

Compilar com o perfil Nula: `source ../perfil/nula-env.sh && cargo build --release`.
