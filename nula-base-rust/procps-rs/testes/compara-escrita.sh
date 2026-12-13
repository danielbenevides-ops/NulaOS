#!/bin/bash
# Erros de escrita: compara C x Rust com stdout em /dev/full, stdout fechado, stderr em /dev/full
# e os dois juntos. Olha só o stderr e o código de saída (o conteúdo da saída muda a cada
# execução, mas a mensagem de erro e o código não). Só lê o sistema: nenhum sinal sai daqui
# (o pkill e o pidwait recebem um nome que não casa com nada).
# Uso: compara-escrita.sh DIR_C DIR_RUST
#   DIR_C: prefixo do procps-ng instalado (com bin/ e sbin/), ex.: /usr ou /tmp/procps-c406
#   DIR_RUST: pasta com links pro nula-procps com os nomes das ferramentas
DC="$1"; DR="$2"; ok=0; bad=0
P=$$
CASOS=(
  "pgrep bash" "pgrep -l -f bash" "pgrep -c nada_xyz_q" "pgrep -V" "pgrep --help" "pgrep -Z"
  "pkill -0 nada_xyz_q" "pkill -V" "pkill -Z" "pidwait nada_xyz_q" "pidwait -V"
  "pidof bash" "pidof -V" "pidof -Z"
  "pmap $P" "pmap -x $P" "pmap -V" "pmap -Z"
  "ps -ef" "ps -p 1 -o pid,comm" "ps -V" "ps --help"
  "vmstat" "vmstat -s" "vmstat -d" "vmstat -f" "vmstat -a -w" "vmstat -V" "vmstat --help" "vmstat -Z" "vmstat 0"
  "w" "w -s -h" "w -V" "w -Z"
  "free" "free -h -w -t -v" "free -L" "free -c 2 -s 0.01" "free -V" "free --help" "free -Z" "free -s 0"
  "uptime" "uptime -p" "uptime -r" "uptime -s" "uptime -V" "uptime --help" "uptime -Z"
  "sysctl kernel.hostname" "sysctl -n kernel.ostype kernel.osrelease" "sysctl -V" "sysctl -Z" "sysctl nao.existe"
  "pwdx $P" "pwdx 1" "pwdx -V" "pwdx -Z"
)
T=$(mktemp -d /tmp/procps-escrita.XXXX)
for c in "${CASOS[@]}"; do
  set -- $c; f=$1; shift
  C=$DC/bin/$f; [ -e "$C" ] || C=$DC/sbin/$f
  R=$DR/$f
  for modo in cheio fechado errcheio ambos; do
    for lado in C R; do
      if [ $lado = C ]; then b=$C; else b=$R; fi
      case $modo in
        cheio)    (cd /tmp; "$b" "$@" >/dev/full 2>$T/e; echo $? >$T/rc) ;;
        fechado)  (cd /tmp; "$b" "$@" >&- 2>$T/e; echo $? >$T/rc) ;;
        errcheio) (cd /tmp; "$b" "$@" >/dev/null 2>/dev/full; echo $? >$T/rc); : >$T/e ;;
        ambos)    (cd /tmp; "$b" "$@" >&- 2>/dev/full; echo $? >$T/rc); : >$T/e ;;
      esac
      sed "s|^$b:|$f:|" $T/e > $T/e$lado; cp $T/rc $T/rc$lado
    done
    if cmp -s $T/eC $T/eR && cmp -s $T/rcC $T/rcR; then ok=$((ok+1)); else
      bad=$((bad+1)); echo "DIFERE: $c ($modo)"
      echo "  C:    rc=$(cat $T/rcC) $(head -c 200 $T/eC | tr '\n' '|')"
      echo "  Rust: rc=$(cat $T/rcR) $(head -c 200 $T/eR | tr '\n' '|')"
    fi
  done
done
rm -rf "$T"
echo "escrita: iguais=$ok diferentes=$bad"
