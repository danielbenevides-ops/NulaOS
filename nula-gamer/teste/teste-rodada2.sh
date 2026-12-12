#!/bin/bash
# Teste da rodada 2: tela (blanking/modeline), C6, núcleo do barulho, folga de timer,
# memória fria, pageout no ausente e aviso de memória da GPU presa.
# Roda como root (afinidade e timerslack de outros processos). Usa as CPUs de verdade desta máquina:
# a última CPU vira o "núcleo do barulho".
D0=$(cd "$(dirname "$0")" && pwd)
B=${B:-${CARGO_TARGET_DIR:-$D0/../target}/release/nula-gamer}
T=$(mktemp -d /tmp/ng2.XXXX); R=$T/raiz
export NULA_GAMER_RAIZ=$R NULA_GAMER_RUN=$T/run NULA_GAMER_CONFIG=$T/conf NULA_GAMER_SV=$T/bin/sv NULA_GAMER_PROC=$T/fproc NULA_GAMER_DADOS=$T/dados
mkdir -p $T/bin $T/run $T/fproc
python3 -I $D0/fake.py $R criar
N=$(nproc); U=$((N-1))
w() { mkdir -p "$(dirname "$R/$1")"; printf '%s\n' "$2" > "$R/$1"; }
TODAS="0-$U"; JOGO="0-$((U-1))"
w sys/devices/system/cpu/online "$TODAS"
w sys/devices/system/cpu/cpu$U/topology/thread_siblings_list "$U"
w sys/devices/virtual/workqueue/cpumask "$(printf '%x' $(( (1<<N)-1 )))"
printf ' 42:  0 0 0 0  PCI-MSIX-0000:01:00.0  0-edge  nvme0q0\n 43:  0 0 0 0  PCI-MSIX-0000:06:00.0  0-edge  amdgpu\n' > $R/proc/interrupts
w proc/irq/42/smp_affinity_list "$TODAS"; w proc/irq/43/smp_affinity_list "$TODAS"
printf '0: 300Mhz \n1: 1000Mhz \n2: 2000Mhz *\n' > $R/sys/class/drm/card1/device/pp_dpm_mclk
for i in 0 1 2; do n=(POLL C1 C2); w sys/devices/system/cpu/cpu0/cpuidle/state$i/name ${n[$i]}; w sys/devices/system/cpu/cpu0/cpuidle/state$i/disable 0; done
w sys/devices/system/cpu/cpu0/cpuidle/state2/disable 1
# EDID com um modo 1080p144 "apertado" (332,75 MHz, 2080x1111): ~194 µs de blanking
python3 -I - "$R/sys/class/drm/card1-DP-1/edid" <<'P'
import sys
e = bytearray(128); e[:8] = bytes([0,255,255,255,255,255,255,0])
d = bytearray(18); d[0:2] = (33275).to_bytes(2,'little')
d[2]=1920&255; d[3]=160; d[4]=((1920>>8)<<4); d[5]=1080&255; d[6]=31; d[7]=((1080>>8)<<4)
e[54:72] = d
open(sys.argv[1],'wb').write(bytes(e))
P

cat > $T/bin/sv <<E2
#!/bin/sh
echo "\$@" >> $T/sv.log
exit 0
E2
chmod +x $T/bin/sv
cp "$(readlink -f "$(command -v python3)")" $T/bin/syncthing
cp "$(command -v sleep)" $T/bin/niri; cp "$(command -v sleep)" $T/bin/navegador; cp "$(command -v yes)" $T/bin/compilando
chmod 755 $T $T/bin; chmod 755 $T/bin/*
cat > $T/conf <<E2
espera_saida = 2
ausente_apos = 4
amostra = 0.5
memoria_fria_min = 0.05
scx_jogo =
E2
ok=0; falha=0
confere() { if [ "$2" = "$3" ]; then ok=$((ok+1)); echo "  ok  $1 = $3"; else falha=$((falha+1)); echo "  FALHA $1: esperado '$3', veio '$2'"; fi; }
tem() { if grep -q -- "$3" "$2"; then ok=$((ok+1)); echo "  ok  $1"; else falha=$((falha+1)); echo "  FALHA $1: '$3' não achado em $2"; fi; }
cpus() { grep Cpus_allowed_list /proc/$1/status | awk '{print $2}'; }
cpus_t() { local r=""; for t in /proc/$1/task/*; do r="$r $(grep Cpus_allowed_list $t/status | awk '{print $2}')"; done; echo $r | tr ' ' '\n' | sort -u | tr '\n' ' ' | sed 's/ $//'; }
folga() { local r=""; for t in /proc/$1/task/*; do r="$r $(cat /proc/${t##*/}/timerslack_ns)"; done; echo $r | tr ' ' '\n' | sort -u | tr '\n' ' ' | sed 's/ $//'; }
estado() { cat $T/run/estado 2>/dev/null; }
espera() { for i in $(seq 1 $2); do estado | grep -q "$1" && return 0; sleep 0.2; done; return 1; }
v() { head -1 $R/$1; }
U1="setpriv --reuid=1000 --regid=1000 --clear-groups"   # direto (sem função), pro $! ser o próprio programa

echo "== checar: tela, C6"
$B checar > $T/checar.txt 2>&1
tem "blanking curto detectado" $T/checar.txt "1920x1080 a 144 Hz, blanking 19[0-9] µs -> curto"
tem "modo CVT-RB pro niri" $T/checar.txt 'output "DP-1":  modeline 346.50 1920 1968 2000 2080 1080 1083 1088 1157'
tem "aviso do C6 desligado" $T/checar.txt "Global C-state Control"
tem "núcleos achados" $T/checar.txt "nucleos: jogo=.* barulho=$U"

echo "== serviços de fundo antes e depois do daemon"
$U1 $T/bin/syncthing -I -c "b=bytearray(b'x'*(48<<20)); import time; time.sleep(600)" & S1=$!
$U1 $T/bin/niri 600 & NI=$!
sleep 0.5
$B daemon 2> $T/daemon.log & D=$!
espera "modo=eco" 25
confere "folga do syncthing no eco (10 ms)" "$(folga $S1)" 10000000
$U1 $T/bin/syncthing -I -c "import time; time.sleep(600)" & S2=$!
sleep 0.5
confere "syncthing aberto depois também ganha folga" "$(folga $S2)" 10000000
confere "niri não ganha folga" "$(folga $NI)" 50000

echo "== ausente: pageout nos serviços de fundo, memória fria"
espera "modo=ausente" 60 && confere modo ausente ausente || confere modo "$(head -1 $T/run/estado)" modo=ausente
sleep 0.5
tem "pageout no ausente" $T/daemon.log "ausente: .* MB dos serviços de fundo mandados pro zram"
echo "  $(grep -o "ausente: .* zram" $T/daemon.log)"
sleep 4
tem "memória fria em processo parado" $T/daemon.log "memória fria: .* processo(s) parado(s)"

echo "== jogo abre; CPU de fundo de verdade liga a separação"
bash -c 'exec -a "C:\\Games\\Teste\\Jogo.exe" sleep 600' & J=$!
espera "modo=jogo" 50
sleep 0.3
confere "folga do jogo (1 ns)" "$(folga $J)" 1
confere "folga do syncthing volta ao padrão no jogo" "$(folga $S1)" 50000
confere "ainda sem separar (sem barulho)" "$(estado | grep -o 'separado=[a-z]*')" separado=nao
$U1 $T/bin/compilando > /dev/null & Y=$!
t0=$(date +%s)
espera "separado=sim" 60
echo "  separou em $(( $(date +%s)-t0 )) s; $(estado | grep -o 'fundo=[0-9]*%')"
confere separado "$(estado | grep -o 'separado=[a-z]*')" separado=sim
confere "jogo nas CPUs do jogo" "$(cpus_t $J)" "$JOGO"
confere "barulho no último núcleo" "$(cpus_t $Y)" "$U"
confere "syncthing no último núcleo" "$(cpus_t $S1)" "$U"
confere "niri fica livre" "$(cpus $NI)" "$TODAS"
confere "daemon fica livre" "$(cpus $D)" "$TODAS"
confere "workqueue no barulho" "$(v sys/devices/virtual/workqueue/cpumask)" "$(printf '%x' $((1<<U)))"
confere "IRQ do NVMe no barulho" "$(v proc/irq/42/smp_affinity_list)" "$U"
confere "IRQ da GPU fica" "$(v proc/irq/43/smp_affinity_list)" "$TODAS"
$U1 $T/bin/navegador 600 & NV=$!
sleep 0.5
confere "programa aberto depois vai pro barulho" "$(cpus $NV)" "$U"

echo "== crash no meio + restaurar"
kill -9 $D; wait $D 2>/dev/null
$B restaurar > $T/rest.txt 2>&1
confere "jogo solto depois do restaurar" "$(cpus_t $J)" "$TODAS"
confere "barulho solto depois do restaurar" "$(cpus_t $Y)" "$TODAS"
confere "workqueue restaurada" "$(v sys/devices/virtual/workqueue/cpumask)" "$(printf '%x' $(( (1<<N)-1 )))"
confere "IRQ restaurada" "$(v proc/irq/42/smp_affinity_list)" "$TODAS"
rm -f $T/run/estado

echo "== volta o daemon; barulho some e junta sozinho"
$B daemon 2>> $T/daemon.log & D=$!
espera "separado=sim" 80
confere "separou de novo" "$(estado | grep -o 'separado=[a-z]*')" separado=sim
kill $Y; wait $Y 2>/dev/null
t0=$(date +%s)
espera "separado=nao" 600
echo "  juntou em $(( $(date +%s)-t0 )) s (fundo agora: $(estado | grep -o 'fundo=[0-9]*%'))"
confere "juntou" "$(estado | grep -o 'separado=[a-z]*')" separado=nao
confere "jogo de volta em todas" "$(cpus_t $J)" "$TODAS"
confere "navegador de volta em todas" "$(cpus $NV)" "$TODAS"
confere "workqueue de volta" "$(v sys/devices/virtual/workqueue/cpumask)" "$(printf '%x' $(( (1<<N)-1 )))"

echo "== jogo fecha"
kill $J; wait $J 2>/dev/null
espera "modo=eco" 40 || espera "modo=ausente" 40
confere "folga do syncthing volta pros 10 ms" "$(folga $S1)" 10000000

echo "== memória da GPU presa no máximo com a placa parada (60 s)"
espera "aviso: memória da GPU presa" 400
tem "aviso no estado" $T/run/estado "aviso: memória da GPU presa"
printf '0: 300Mhz *\n1: 1000Mhz \n2: 2000Mhz \n' > $R/sys/class/drm/card1/device/pp_dpm_mclk

echo "== saída limpa"
kill $D; wait $D 2>/dev/null
confere "folga do syncthing devolvida" "$(folga $S1)" 50000
tem "log sem pânico" <(grep -c panicked $T/daemon.log || true) "^0$"
kill $S1 $S2 $NI $NV 2>/dev/null; wait $S1 $S2 $NI $NV 2>/dev/null
echo "== resultado: $ok ok, $falha falha(s)"
[ $falha = 0 ] && rm -rf $T || echo "log em $T"
exit $falha
