#!/bin/bash
# Teste de integração do Nulit: roda ele como PID 1 de verdade num namespace (pid, mount, uts, net)
# dentro de um chroot e confere dependências, prontidão por fd e por sd_notify, único que falha,
# reinício com espera, ativação por socket, usuário, log em arquivo, parar/iniciar e desligamento.
# uso: integracao.sh <rootfs base> <binário nulit>     (precisa ser root)
set -e
BASE=$1; NULIT=$2
R=$(mktemp -d /tmp/nulit-teste.XXXX)
cp -a "$BASE"/. "$R"/
install -m755 "$NULIT" "$R/usr/local/sbin/nulit"
ln -sf /usr/local/sbin/nulit "$R/usr/local/sbin/poweroff"
S=$R/etc/nulit/servicos; rm -rf "$R/etc/nulit"; mkdir -p "$S"
printf 'raiz = ro\ntmp = nao\ncgroup2 = nao\nespera_desligar_ms = 1000\n' > "$R/etc/nulit/nulit.conf"
sv() { printf '%b' "$2" > "$S/$1"; }
sv unico      'tipo = unico\nexec = sh -c "sleep 0.2; touch /run/unico-feito"\n'
sv depois     'depende = unico\nexec = sh -c "[ -e /run/unico-feito ] && touch /run/depois-ok; exec sleep 1000"\n'
sv falha      'tipo = unico\nexec = /bin/false\n'
sv nunca      'depende = falha\nexec = sh -c "touch /run/nunca-subiu; exec sleep 1000"\n'
sv fdpronto   'pronto = fd:3\nexec = sh -c "sleep 0.3; touch /run/fd-marca; echo >&3; exec sleep 1000"\n'
sv aposfd     'depende = fdpronto\nexec = sh -c "[ -e /run/fd-marca ] && touch /run/aposfd-ok; exec sleep 1000"\n'
sv notif      'pronto = notify\nexec = /notif.sh\n'
sv aposnotif  'depende = notif\nexec = sh -c "[ -e /run/notif-marca ] && touch /run/aposnotif-ok; exec sleep 1000"\n'
sv sob        'socket = tcp:7777\nexec = sh -c "echo \\$LISTEN_FDS \\$LISTEN_PID \\$\\$ > /run/sob-ativo; exec sleep 1000"\n'
sv morre      'exec = sh -c "echo x >> /run/morre-contagem; exit 1"\n'
sv ninguem    'usuario = nobody\nexec = sh -c "id -u > /tmp/uid-ninguem; exec sleep 1000"\n'
sv comlog     'log = /run/comlog.txt\nexec = sh -c "echo ola do log; exec sleep 1000"\n'
sv teimoso    'exec = sh -c "trap \\"\\" TERM; while :; do sleep 0.1; done"\n'
sv teste      'tipo = unico\nexec = /teste.sh\n'
printf '#!/bin/sh\nsleep 0.3; touch /run/notif-marca; exec systemd-notify --pid=$$ --ready --exec \\; sleep 1000\n' > "$R/notif.sh"; chmod 755 "$R/notif.sh"
cat > "$R/teste.sh" <<'T'
#!/bin/sh
exec >/resultado.txt 2>&1
ok() { echo "ok - $1"; }; ruim() { echo "FALHA - $1"; }
chk() { if eval "$2"; then ok "$1"; else ruim "$1"; fi; }
sleep 1.5
chk "único roda antes de quem depende dele"   '[ -e /run/depois-ok ]'
chk "quem depende de único que falhou não sobe" '[ ! -e /run/nunca-subiu ] && grep -q "^nunca falhou" /run/nulit/estado'
chk "pronto=fd:3 segura quem depende"          '[ -e /run/aposfd-ok ]'
chk "pronto=notify (sd_notify) segura quem depende" '[ -e /run/aposnotif-ok ]'
chk "sob demanda: nada roda antes da conexão"  '[ ! -e /run/sob-ativo ] && grep -q "^sob sob-demanda" /run/nulit/estado'
busybox nc 127.0.0.1 7777 </dev/null >/dev/null 2>&1 &
sleep 0.5
chk "sob demanda: conexão acorda o serviço com LISTEN_FDS=1 e LISTEN_PID certo" 'read a b c < /run/sob-ativo && [ "$a" = 1 ] && [ "$b" = "$c" ]'
n=$(wc -l < /run/morre-contagem)
chk "reinício com espera crescente (morreu $n vezes em ~2 s, não centenas)" '[ "$n" -ge 3 ] && [ "$n" -le 8 ]'
chk "usuario = nobody"                          '[ "$(cat /tmp/uid-ninguem)" = 65534 ]'
chk "log em arquivo"                            'grep -q "ola do log" /run/comlog.txt'
nulit parar depois; sleep 0.3
chk "nulit parar"                               'grep -q "^depois parado 0" /run/nulit/estado'
nulit iniciar depois; sleep 0.3
chk "nulit iniciar"                             'grep -q "^depois pronto" /run/nulit/estado'
chk "nulit tempos"                              'nulit tempos | grep -q "PID 1 entrou"'
chk "nulit verificar mostra a ordem"            'nulit verificar | head -1 | grep -q .'
date +%s%N > /desligou-em
poweroff
T
chmod 755 "$R/teste.sh"
chroot "$R" /usr/local/sbin/nulit compilar >/dev/null
ini=$(date +%s%N)
timeout 30 unshare -fpmun sh -c "mount -t proc proc $R/proc; exec chroot $R /usr/local/sbin/nulit" >/dev/null 2>&1 </dev/null || true
fim=$(date +%s%N)
cat "$R/resultado.txt"
if [ -e "$R/desligou-em" ]; then
  d=$(( (fim - $(cat $R/desligou-em)) / 1000000 ))
  if [ $d -lt 3000 ]; then echo "ok - desligamento com um serviço que ignora TERM: $d ms (espera configurada 1000 ms)"; else echo "FALHA - desligamento levou $d ms"; fi
else echo "FALHA - não chegou a desligar"; fi
umount "$R/proc" 2>/dev/null || true
grep -c '^ok' "$R/resultado.txt" >/dev/null
total_falhas=$(grep -c '^FALHA' "$R/resultado.txt" || true)
rm -rf "$R"
[ "$total_falhas" = 0 ]
