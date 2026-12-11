# Como revisar um PR do Acervo

O CI roda `acervo verificar` em cada template mudado; ele só reprova o óbvio.
O revisor humano olha o resto:

- [ ] `distfiles` aponta pro projeto oficial (homepage/release), em https.
- [ ] O checksum bate com o arquivo (rode `xgensum` você mesmo e compare).
- [ ] O que roda no build é o que o projeto manda (`build_style` certo, sem passos estranhos).
- [ ] Nada baixa coisa durante o build; nada escreve fora do `${DESTDIR}`.
- [ ] `INSTALL`/`REMOVE`, se existirem, fazem só o mínimo e você entende cada linha.
- [ ] Sem setuid, sem mexer em `/etc/sudoers*`, PAM, polkit, sem serviço que sobe sozinho.
- [ ] A licença está certa e é instalada (`vlicense`).
- [ ] Numa atualização, leia o diff inteiro, não só a versão.

Dois revisores pra pacote novo; um basta pra só subir versão.
Na dúvida, não aprove: o usuário confia que alguém leu.
