#!/bin/bash
# Teste ponta a ponta do acervo, como usuário comum (nunca root).
# Usa um Acervo local (git), um void-packages de mentira (xbps-src-falso) e
# instala numa raiz que é do próprio usuário, com o xbps em Rust do NulaOS.
#
# uso: ./acervo-e2e.sh <pasta-com-xbps-*> [binário do acervo]
set -u
XB=${1:?uso: $0 <pasta com os binários xbps-*> [acervo]}
ACERVO=${2:-acervo}
AQUI=$(cd "$(dirname "$0")" && pwd)
W=$(mktemp -d /tmp/acervo-e2e.XXXXXX)
export PATH="$XB:$PATH" HOME="$W/home" GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@t GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@t
export XDG_CACHE_HOME="$W/home/.cache" XDG_STATE_HOME="$W/home/.state"
mkdir -p "$HOME" "$W/vp/srcpkgs/bash" "$W/vp/etc" "$W/raiz"
cp "$AQUI/xbps-src-falso" "$W/vp/xbps-src"
cp -r "$AQUI/modelo" "$W/remoto"
git -C "$W/remoto" init -q -b main && git -C "$W/remoto" add -A && git -C "$W/remoto" commit -qm inicial
cat >"$W/acervo.conf" <<X
repositorio=$W/remoto
void_packages=$W/vp
raiz=$W/raiz
elevar=
volta=nao
X
export ACERVO_CONF="$W/acervo.conf"

OK=0; FALHA=0
passo() { # nome, condição
	if eval "$2"; then echo "PASS  $1"; OK=$((OK+1)); else echo "FALHA $1"; FALHA=$((FALHA+1)); echo "----- saída:"; tail -20 "$W/log"; fi
}
a() { "$ACERVO" "$@" >"$W/log" 2>&1; }

a sincronizar;                          passo "sincronizar baixa o Acervo (3 pacotes)" 'grep -q "3 pacotes" $W/log'
a buscar ola;                           passo "buscar acha ola-nula e libola-nula" 'grep -q ola-nula $W/log && grep -q libola-nula $W/log'
a -Ss biblioteca;                       passo "-Ss (estilo yay) busca na descrição" 'grep -q libola-nula $W/log && ! grep -q "acervo/.*ola-nula 1" <(grep -v libola $W/log)'
a info ola-nula;                        passo "info mostra que nunca foi revisado" 'grep -q "Revisado.*nunca" $W/log'
a instalar perigoso --sim;              passo "template com curl|sh é barrado mesmo com --sim" 'grep -q "curl|sh" $W/log && grep -q "não vou compilar" $W/log && [ ! -e $W/raiz/usr/bin/perigoso ]'
echo n | a instalar ola-nula;           passo "responder não cancela e não instala nada" 'grep -q cancelado $W/log && [ ! -e $W/raiz/usr/bin/ola-nula ]'
printf 's\ns\n' | a instalar ola-nula;  passo "instalar puxa a dependência libola-nula do Acervo" 'grep -q "também vem do Acervo (dependência): libola-nula" $W/log'
passo "primeira vez mostra o template inteiro" 'grep -q "primeira vez" $W/log'
passo "ola-nula 1.0 instalado na raiz" '[ "$(xbps-query -r $W/raiz -p pkgver ola-nula 2>/dev/null)" = ola-nula-1.0_1 ]'
passo "o programa instalado roda" '[ "$($W/raiz/usr/bin/ola-nula)" = "ola-nula 1.0" ]'
passo "estado guarda os 2 commits revisados" '[ $(wc -l <$HOME/.state/acervo/instalados) = 2 ]'

# alguém atualiza o pacote no Acervo
sed -i 's/^version=1.0/version=1.1/; s/^short_desc=.*/short_desc="Programa de teste do Acervo, agora 1.1"/' "$W/remoto/srcpkgs/ola-nula/template"
git -C "$W/remoto" commit -qam "ola-nula: 1.1"
echo s | a -Syu;                        passo "atualizar vê 1.0_1 -> 1.1_1" 'grep -q "ola-nula: 1.0_1 -> 1.1_1" $W/log'
passo "atualizar mostra só o diff desde a revisão" 'grep -q "^-version=1.0" $W/log && grep -q "^+version=1.1" $W/log && ! grep -q "primeira vez" $W/log'
passo "dependência sem mudança não pergunta de novo" 'grep -q "já revisou esta versão" $W/log'
passo "ola-nula 1.1 instalado" '[ "$($W/raiz/usr/bin/ola-nula)" = "ola-nula 1.1" ]'
a atualizar;                            passo "rodar de novo: tudo em dia" 'grep -q "tudo em dia" $W/log'

# pacote que já existe no Void oficial
mkdir -p "$W/remoto/srcpkgs/bash" && sed 's/ola-nula/bash/g' "$W/remoto/srcpkgs/ola-nula/template" >"$W/remoto/srcpkgs/bash/template"
git -C "$W/remoto" add -A && git -C "$W/remoto" commit -qm "bash por cima do oficial"
a sincronizar; a instalar bash --sim;   passo "não deixa o Acervo trocar um pacote oficial sem --sobrescrever" 'grep -q "existe no Void oficial e no Acervo" $W/log'

a lista;                                passo "lista mostra o que veio do Acervo" 'grep -q "ola-nula 1.1_1" $W/log'
a remover ola-nula;                     passo "remover tira o pacote e o estado" '[ ! -e $W/raiz/usr/bin/ola-nula ] && ! grep -q "^ola-nula " $HOME/.state/acervo/instalados'
a verificar "$W/remoto/srcpkgs/perigoso"; rc=$?
passo "verificar reprova o template perigoso (código 2)" '[ $rc = 2 ]'
a verificar "$W/remoto/srcpkgs/libola-nula"; rc=$?
passo "verificar aprova um template limpo" '[ $rc = 0 ]'

echo
echo "TOTAL: $OK passaram, $FALHA falharam  (pasta: $W)"
[ $FALHA = 0 ]
