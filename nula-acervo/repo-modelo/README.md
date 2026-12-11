# nula-acervo (modelo)

Modelo do repositório do Acervo. Pra criar o repositório de verdade:

1. Crie o repositório (ex.: `danielbenevides-ops/nula-acervo`, que é o padrão no `acervo.conf`).
2. Copie esta pasta pra raiz dele, mais `ENVIAR.md` e `REVISAR.md`.
3. Copie `nula-acervo/acervo` do NulaOS pra `ferramentas/acervo` (o CI compila o lint dele).

O exemplo `srcpkgs/mangojuice` veio do AUR com `acervo aur` e foi revisado à mão;
o checksum está de propósito sem preencher e o CI reprova até alguém rodar o `xgensum`.
