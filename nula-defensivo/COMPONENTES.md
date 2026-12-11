# Quais partes do NulaOS ganham com a arquitetura defensiva

A regra do Gerenciador de Tarefas (como o Dave Plummer conta): a ferramenta que você
usa quando o sistema engasga tem que ser a última coisa a engasgar. Então ela é
pequena, tem uma instância só, fica na RAM, tem prioridade reservada, só redesenha o
que mudou e, se falhar, falha de um jeito seguro.

Isso vale pra quem precisa responder **justamente quando o resto não responde**. Não
vale pra tudo: um editor ou um navegador não ganham nada travando RAM, e se todo mundo
tiver prioridade alta, ninguém tem.

## Ordem de prioridade

| # | Componente | Por que ganha | Padrões que mais importam | Estado |
|---|---|---|---|---|
| 1 | **Matador de OOM** (`nula-oom`) | Decide quem morre quando a RAM acaba. Se ele mesmo for pra fila da CPU ou tiver página fora da RAM, o kernel congela antes dele agir. | RAM travada, nice -20 + SCHED_RR, oom_score_adj -1000, leitura do /proc sem alocar, pidfd + process_mrelease | **feito** |
| 2 | **Console de emergência** (`nula-sos`) | Último recurso com a interface gráfica travada. Com o limite de processos estourado, o bash não consegue rodar nem `ps`. | Nada de fork: os comandos rodam dentro do processo; RAM travada; binário estático (não depende de libc.so) | **feito** |
| 3 | **Monitor de processos** (`nula-top`) | É o que você abre quando está lento. Se demorar pra abrir ou travar, não serve pra nada. | Instância única, RAM travada, prioridade, damage-only, primeira tela antes da parte lenta da defesa | **feito** |
| 4 | **Tela de bloqueio** (`nula-trava`) | Se travar, você fica trancado pra fora; se cair, a sessão fica exposta. | Falhar fechado (ext-session-lock-v1: se o travador morrer a tela continua travada), RAM travada (a senha nunca vai pro disco/zram), senha em buffer preso e zerado, instância única | **feito** |
| 5 | **Agente de senha** (`nula-senha`, polkit) | Lida com senha: não pode ir pra swap nem abrir duas janelas iguais. | mlock dos buffers de senha, instância única, fila de pedidos, sem GTK/Qt (D-Bus e Wayland direto) | **feito** |
| 6 | **Atalhos globais** (`nula-atalhos`) | Se as páginas dele saírem da RAM, todo atalho do sistema atrasa. | RAM travada, prioridade alta (SCHED_RR), laço por evento, comando sem shell, nada roda com a tela travada | **feito** |
| 7 | OSD de volume/brilho | Apertar a tecla 10 vezes tem que atualizar uma janela só, na hora. | Instância única (a 2ª chamada só manda "+5%" pra 1ª), damage-only | próximo |
| 8 | Menu de energia / desligar | Tem que funcionar com o sistema engasgado, senão a pessoa puxa o cabo. | RAM travada, prioridade, sync antes de agir, falha segura | próximo |
| 9 | Launcher | Apertar Super duas vezes não pode abrir dois. Fica residente pra abrir em milissegundos. | Instância única, residente na RAM, damage-only | depois |
| 10 | `nula-troca` (Nula ⇄ Windows) | Mexe em boot e hibernação: se falhar no meio, tem que voltar pro estado anterior. | Falha segura, instância única | depois |

Fica de fora de propósito: compositor (o niri já cuida da própria prioridade),
barra/painel e notificações (ficar fora da RAM por um segundo não machuca ninguém).

## Cuidado de segurança

Os riscos da tela de bloqueio, do agente de senha e dos atalhos estão em `SEGURANCA.md`.

Um `nula-sos` rodando como root direto no tty12, sem login, seria um terminal root pra
qualquer um com o teclado na mão. Por isso o pacote **não** liga isso. O próximo passo
é o nula-sos pedir a senha (PAM) antes de liberar os comandos, mantendo o processo já
carregado e travado na RAM.
