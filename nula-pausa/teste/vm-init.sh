#!/bin/sh
# /init da VM de teste (busybox). Caminho principal: cgroup v2 com memory.
/bin/busybox --install -s /bin
export PATH=/bin NULA_PAUSA_SEM_AVISO=1
mount -t proc proc /proc; mount -t sysfs sys /sys; mount -t devtmpfs dev /dev
mount -t tmpfs run /run; mount -t tmpfs tmp /tmp
mount -t cgroup2 -o nsdelegate cgroup2 /sys/fs/cgroup
echo +memory > /sys/fs/cgroup/cgroup.subtree_control
for m in zram lz4_compress lz4 zstd; do insmod /lib/modules/$m.ko 2>/dev/null; done
echo "== VM: $(uname -r), $(nproc) CPU, $(awk '/MemTotal/{printf "%d MB", $2/1024}' /proc/meminfo), cgroup2: $(cat /sys/fs/cgroup/cgroup.controllers)"
OK=0; F=0
confere() { if [ "$2" = "$3" ]; then echo "  ok  $1 = $2"; OK=$((OK+1)); else echo "  FALHA $1: esperado '$3', veio '$2'"; F=$((F+1)); fi; }
contem() { if echo "$3" | grep -q -- "$2"; then echo "  ok  $1"; OK=$((OK+1)); else echo "  FALHA $1: '$2' não achado em: $3"; F=$((F+1)); fi; }
ms() { /bin/jogo_falso agora; }
ma() { awk '/MemAvailable/{print $2*1024}' /proc/meminfo; }
mb() { awk -v b=$1 'BEGIN{printf "%d MB", b/1048576}'; }
cgp() { sed -n 's/^0:://p' /proc/$1/cgroup; }
zram() { # algoritmo
    swapoff /dev/zram0 2>/dev/null; echo 1 > /sys/block/zram0/reset
    echo $1 > /sys/block/zram0/comp_algorithm && echo 3G > /sys/block/zram0/disksize && mkswap /dev/zram0 >/dev/null && swapon /dev/zram0
}
conf() { printf 'metodo = %s\npre_carga = ler\npre_carga_quando = antes\nthreads = 2\noffline = jogo_falso\n' "${1:-auto}" > /etc/nula-pausa.conf; }
sobe() { nula-pausa daemon 2>>/tmp/daemon.log & DM=$!; for i in $(seq 50); do [ -S /run/nula-pausa/ctl ] && break; sleep 0.1; done; }
pronto() { for i in $(seq 600); do grep -q pronto $1 && return; sleep 0.5; done; }
RES=/tmp/res; : > $RES
rodada() { # nome pid log
    local a0=$(ma) t0=$(ms)
    R=$(nula-pausa pausar $2 2>&1); local t1=$(ms)
    contem "pausou ($1)" "pausei jogo_falso" "$R"; echo "$R" | sed 's/^/    /'
    sleep 2
    local a1=$(ma) n0=$(grep -c '^q' $3) z=$(awk '{printf "%d/%d MB", $1/1048576, $2/1048576}' /sys/block/zram0/mm_stat)
    sleep 1; confere "nenhum quadro parado ($1)" "$(grep -c '^q' $3)" "$n0"
    local V=$(ms)
    R=$(nula-pausa voltar $2 2>&1); local t2=$(ms)
    contem "voltou ($1)" "voltou jogo_falso" "$R"
    sleep 8

    set -- $1 $(awk -v V=$V -f /analisar.awk $3)
    confere "continua do quadro seguinte ($1)" "$3" "$(($2+1))"
    echo "$1 | MemAvailable +$(mb $((a1-a0))) | zram $z | pausar $((t1-t0)) ms | voltar $((t2-V)) ms | 1o quadro $4 ms | ritmo $5 ms | pior quadro $6 ms" | tee -a $RES
}

conf; zram lzo-rle; sobe
echo "== 1. jogo aberto pelo 'nula-pausa rodar' (adotado antes de alocar)"
nula-pausa rodar jogo_falso 600 > /tmp/g1.log & G1=$!
pronto /tmp/g1.log
confere "jogo no cgroup dele" "$(cgp $G1)" "/nula-pausa/$G1"
echo "  memory.current: $(mb $(cat /sys/fs/cgroup/nula-pausa/$G1/memory.current))"
sleep 3
nula-pausa pausar $G1 > /tmp/p.txt 2>&1 &
for i in $(seq 100); do grep -q "frozen 1" /sys/fs/cgroup/nula-pausa/$G1/cgroup.events && break; sleep 0.05; done
confere "cgroup congelado" "$(grep frozen /sys/fs/cgroup/nula-pausa/$G1/cgroup.events)" "frozen 1"
wait $!; nula-pausa voltar $G1 >/dev/null; sleep 6
rodada cgroup-adotado-lzo-rle $G1 /tmp/g1.log
confere "continua no cgroup dele" "$(cgp $G1)" "/nula-pausa/$G1"
for alg in lz4 zstd; do zram $alg; sleep 1; rodada cgroup-adotado-$alg $G1 /tmp/g1.log; done
zram lzo-rle
kill -USR1 $G1; wait $G1
contem "dados intactos (jogo 1)" "dados intactos" "$(tail -1 /tmp/g1.log)"

echo "== 2. jogo aberto normal (memória contada na raiz; movido só na pausa)"
jogo_falso 600 > /tmp/g2.log & G2=$!
pronto /tmp/g2.log; sleep 3
confere "jogo na raiz" "$(cgp $G2)" "/"
rodada cgroup-movido-na-pausa $G2 /tmp/g2.log
confere "voltou pra raiz" "$(cgp $G2)" "/"
confere "cgroup da pausa apagado" "$(test -d /sys/fs/cgroup/nula-pausa/$G2 && echo ficou || echo apagado)" apagado

echo "== 3. método sinal na mesma VM (comparação)"
conf sinal; kill -HUP $DM; sleep 0.5
rodada sinal $G2 /tmp/g2.log
conf; kill -HUP $DM; sleep 0.5

echo "== 4. daemon cai com o jogo congelado"
nula-pausa pausar $G2 >/dev/null 2>&1
confere "congelado" "$(grep frozen /sys/fs/cgroup/nula-pausa/$G2/cgroup.events)" "frozen 1"
kill -9 $DM; sleep 1
confere "segue congelado sem daemon" "$(grep frozen /sys/fs/cgroup/nula-pausa/$G2/cgroup.events)" "frozen 1"
rm -f /run/nula-pausa/ctl; sobe
for i in $(seq 100); do grep -q "na partida" /tmp/daemon.log && break; sleep 0.1; done
confere "daemon novo descongelou e devolveu" "$(cgp $G2)" "/"
n=$(grep -c '^q' /tmp/g2.log); sleep 1
contem "quadros andando de novo" "yes" "$([ $(grep -c '^q' /tmp/g2.log) -gt $n ] && echo yes)"
kill -USR1 $G2; wait $G2
contem "dados intactos (jogo 2)" "dados intactos" "$(tail -1 /tmp/g2.log)"

echo "== 5. adoção pela lista do nula-gamer"
mkdir -p /run/nula-gamer; sleep 600 & S=$!
echo "$S sleep" > /run/nula-gamer/jogos.tmp; mv /run/nula-gamer/jogos.tmp /run/nula-gamer/jogos
sleep 1
confere "adotado pelo inotify" "$(cgp $S)" "/nula-pausa/$S"
kill $S; : > /run/nula-gamer/jogos
for i in $(seq 50); do [ -d /sys/fs/cgroup/nula-pausa/$S ] || break; sleep 0.1; done
confere "cgroup vazio apagado" "$(test -d /sys/fs/cgroup/nula-pausa/$S && echo ficou || echo apagado)" apagado

echo "== 6. RAM do daemon parado"
grep -E "VmRSS|VmHWM" /proc/$DM/status | tr '\n' ' '; echo
kill $DM; wait $DM
confere "daemon sem pânico" "$(grep -c panicked /tmp/daemon.log)" 0
echo "== log do daemon"; cat /tmp/daemon.log
echo "== resultado VM: $OK ok, $F falha(s)"
echo "== medições VM:"; cat $RES
swapoff /dev/zram0
echo FIM-VM
poweroff -f
