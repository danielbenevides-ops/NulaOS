# Segurança: tela de bloqueio, agente de senha e atalhos

Os três mexem com teclado e senha, então aqui vai o que eles fazem, o que **não**
fazem e os riscos que sobram. Nenhum deles guarda senha em arquivo, log ou memória
depois do uso.

## nula-trava (tela de bloqueio)

**Como confere a senha.** PAM do jeito padrão, igual ao swaylock: serviço
`nula-trava`, arquivo `/etc/pam.d/nula-trava` com `auth include login`. Só chama
`pam_authenticate` e `pam_setcred(PAM_REFRESH_CRED)`; quem lê o `/etc/shadow` são os
módulos do PAM (o `unix_chkpwd` do pam_unix), não o nula-trava.

**Onde a senha passa.**
- Teclas chegam pelo compositor (wl_keyboard). O compositor sempre vê tudo que você
  digita; isso vale pra qualquer tela de bloqueio no Wayland.
- No nula-trava ela fica num buffer fixo de 512 bytes (`nula_defensivo::segredo`),
  preso na RAM com `mlock` (não vai pra swap nem zram), marcado `MADV_DONTDUMP` (não
  entra em core dump) e zerado com escrita volátil depois de cada tentativa e ao sair.
- O PAM exige que a resposta da conversa venha em `malloc`. Essa cópia passa a ser do
  PAM: o pam_unix apaga antes de liberar, mas um módulo de terceiros pode não apagar.
  É o mesmo risco do swaylock e de qualquer programa que use PAM.

**Falha fechada.** Usa o protocolo `ext-session-lock-v1`: se o nula-trava morrer,
travar ou for morto com `kill -9`, o compositor **continua** com a tela travada (o
niri e o sway pintam a tela de uma cor só) até outro travador assumir. Ele ignora
TERM/INT/HUP/QUIT, e `panic=abort` faz um erro interno virar "fica travado", nunca
"destrava". Se o compositor não tiver `ext-session-lock-v1`, ele **sai com erro** em
vez de fingir que travou com uma janela por cima.

**Outros pontos.**
- Instância única: chamar de novo com a tela já travada não abre outra.
- Não tem limite próprio de tentativas. O atraso depois de errar vem do PAM
  (pam_unix/pam_faildelay); bloqueio por excesso de erros é com o `pam_faillock`, se
  você ativar no `login`.
- É linkado com a glibc (não estático): o PAM carrega módulos com `dlopen`, o que não
  funciona com musl estático. Se a libpam ou a glibc estiverem quebradas, ele não
  trava (e avisa). Depois de travar, tudo que ele usa fica preso na RAM.
- Como usuário comum, o limite de memória travada é 8 MB; por isso ele trava tudo
  menos a imagem da tela (memória compartilhada com o compositor, que não tem senha).
  Custo: uns 4,6 MB de RAM presa enquanto a tela está travada.

## nula-senha (agente do polkit)

**Ele não confere senha.** Quem confere é o `polkit-agent-helper-1` do próprio
polkit (setuid root), com o PAM do polkit (`/etc/pam.d/polkit-1`). O nula-senha só
desenha a janela, recebe as teclas e manda a senha uma vez pelo stdin do helper (um
pipe do kernel). É o mesmo caminho do polkit-gnome e do lxpolkit.

**Onde a senha passa.** Mesmo buffer preso e zerado do nula-trava. Ela é escrita no
pipe do helper e apagada logo depois. Esc cancela e devolve `Cancelled` pro polkit.

**Riscos que sobram.**
- **Janela falsa.** Qualquer programa da sessão pode desenhar uma janela parecida e
  pedir sua senha. Isso vale pra todo agente de polkit no Wayland e no X. A janela
  mostra a mensagem que o polkit mandou e **para qual usuário** é a senha ("senha de
  dani" ou "senha de root"); desconfie se pedir senha sem você ter mandado nada.
- **Qual identidade.** Se o polkit aceitar mais de uma, ele escolhe você; se você não
  estiver na lista, root; senão a primeira. Ele não pergunta (o pkttyagent pergunta).
- Precisa de uma sessão do elogind (no Void, o polkit usa o elogind pra saber de quem
  é a sessão). Sem sessão, dá pra registrar pra um processo com `--processo PID`.
- Uma janela por vez; pedidos novos esperam na fila. Se o polkit cancelar, fecha.
- Dinâmico pelo mesmo motivo do nula-trava (xkbcommon).

## nula-atalhos (atalhos globais)

**Lê o teclado direto do kernel** (`/dev/input/event*`). Quem pode ler isso vê
**todas** as teclas da máquina, inclusive senhas digitadas em outros programas. Não
existe jeito de ler só os atalhos. Duas formas de rodar:

1. Como seu usuário, no grupo `input`. Simples, mas aí qualquer programa seu também
   pode ler o teclado (o grupo vale pro usuário inteiro).
2. Como root, com `--usuario SEU_NOME`: só o daemon lê o teclado, e cada comando de
   atalho roda como você (setgid/initgroups/setuid antes do exec). O config vem de
   `/etc/nula/atalhos` (de root) ou de `-c`. **Não** aponte `-c` pra um arquivo que
   seu usuário possa editar quando rodar como root: quem edita o config escolhe o que
   roda.

**Com a tela travada, nenhum atalho roda.** O evdev vê as teclas mesmo com a tela de
bloqueio, então sem isso daria pra abrir um terminal por trás dela. O nula-atalhos
confere se o nula-trava está ativo (procura o socket dele em `/proc/net/unix`) antes
de rodar qualquer comando. Com outro travador (swaylock etc.) isso **não** funciona.

**Outros pontos.**
- Comando sem `| ; & $ < > ` + aspas etc. roda direto com `posix_spawn`, sem shell
  (não dá pra injetar nada pelo nome de arquivo). Com esses caracteres, vai por
  `/bin/sh -c`, como no sxhkd.
- Repetição de tecla segurada não dispara de novo (de propósito).
- Estático (musl), mesmo motivo das ferramentas de emergência.

## O que não foi testado

Tudo foi testado num Ubuntu 24.04 na nuvem, com o sway sem tela, porque daqui não dá
pra baixar do mirror do Void. Falta testar no Void com o niri, com elogind, com
teclado de verdade (a VM não tem `/dev/input`; o nula-atalhos foi testado lendo
eventos de um FIFO) e com o `polkit-agent-helper-1` do Void.
