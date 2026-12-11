# Como mandar um pacote pro Acervo

1. Faça um fork do repositório do Acervo e crie `srcpkgs/<nome>/template`
   (formato do void-packages; o manual do xbps-src vale igual).
   Vindo do AUR: `acervo aur <nome>` gera um rascunho; resolva todas as linhas `REVISAR`.
2. Preencha o checksum com `xgensum -i <nome>` (pacote `xtools`).
3. Rode `acervo verificar srcpkgs/<nome>`: tem que dar **APROVADO**.
4. Compile e instale na sua máquina: `acervo instalar --so-compilar ./srcpkgs/<nome>`
   (ou copie a pasta pro seu void-packages e use `./xbps-src pkg <nome>`).
5. Abra um pull request com **um pacote por PR** e diga no texto:
   de onde vem o fonte, se você testou e em qual hardware.

Regras:
- Se o pacote já existe no Void oficial, ele não entra no Acervo. Mande pro void-packages.
- Fonte primeiro. Pacote `-bin` só quando não há como compilar (ex.: binário fechado),
  com `restricted` ou `nonfree` quando a licença pedir.
- Versão fixa. Nada de `-git` que baixa o último commit na hora do build.
- Nada de rede durante `do_build`/`do_install`: tudo vem por `distfiles`.
- Serviços em runit (`files/<serviço>/run` + `vsv`), nunca systemd.
- `INSTALL`/`REMOVE` só se não houver outro jeito; eles rodam como root.
