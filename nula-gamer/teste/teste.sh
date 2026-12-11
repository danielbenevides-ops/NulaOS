#!/bin/bash
# Teste ponta a ponta do nula-gamer num sysfs de mentira.
B=/home/claude/nulaos/nula-gamer/target/release/nula-gamer
T=$(mktemp -d /tmp/ng.XXXX); R=$T/raiz; export NULA_GAMER_RAIZ=$R NULA_GAMER_RUN=$T/run NULA_GAMER_CONFIG=$T/conf NULA_GAMER_SV=$T/bin/sv
mkdir -p $T/bin $T/run
python3 -I /home/claude/teste-gamer/fake.py $R criar
mkdir -p $R/sys/kernel/sched_ext
python3 -I /home/claude/teste-gamer/fake.py $R emular & EMU=$!
cat > $T/bin/sv <<E2
#!/bin/sh
echo "\$@" >> $T/sv.log
[ "\$1" = status ] && echo "run: \$2: (pid 1) 10s"
exit 0
E2
cat > $T/bin/scx_lavd <<E2
#!/bin/sh
echo "inicio \$@" >> $T/scx.log
trap 'echo fim >> $T/scx.log; exit 0' INT
while :; do sleep 0.2; done
E2
printf '#!/bin/sh\nexec sleep 30\n' > $T/bin/reaper
chmod +x $T/bin/*
export PATH=$T/bin:$PATH
cat > $T/conf <<E2
espera_saida = 2
pausar_servicos = cronie
gpu_limite_eco = 80
E2
v() { cat $R/$1 | head -1; }
ok=0; falha=0
confere() { if [ "$2" = "$3" ]; then ok=$((ok+1)); echo "  ok  $1 = $3"; else falha=$((falha+1)); echo "  FALHA $1: esperado '$3', veio '$2'"; fi; }
cur() { grep '\*' $R/sys/class/drm/card1/device/pp_power_profile_mode | awk '{print $1}'; }
C=sys/devices/system/cpu
G=sys/class/drm/card1/device

$B daemon 2> $T/daemon.log & D=$!
sleep 1
echo "== modo eco (padrão)"
confere epp "$(v $C/cpu5/cpufreq/energy_performance_preference)" balance_power
confere gpu_nivel "$(v $G/power_dpm_force_performance_level)" auto
confere gpu_perfil "$(cur)" 2
confere gpu_limite "$(v $G/hwmon/hwmon3/power1_cap)" 116000000
confere boost "$(v $C/cpufreq/boost)" 1

echo "== jogo do Windows abre"
t0=$(date +%s%N)
bash -c 'exec -a "C:\\Games\\Teste\\Jogo.exe" sleep 30' & J=$!
for i in $(seq 1 100); do grep -q "modo=jogo" $T/run/estado 2>/dev/null && break; sleep 0.01; done
t1=$(date +%s%N); echo "  troca em $(( (t1-t0)/1000000 )) ms"
sleep 0.3
confere epp "$(v $C/cpu11/cpufreq/energy_performance_preference)" performance
confere gpu_nivel "$(v $G/power_dpm_force_performance_level)" manual
confere gpu_perfil "$(cur)" 1
confere gpu_limite "$(v $G/hwmon/hwmon3/power1_cap)" 145000000
confere compaction "$(v proc/sys/vm/compaction_proactiveness)" 0
confere sv_down "$(grep -c 'down cronie' $T/sv.log)" 1
confere nice "$(ps -o ni= -p $J | tr -d ' ')" -5
confere scx "$(grep -c 'inicio --performance' $T/scx.log)" 1

echo "== jogo fecha (espera 2 s)"
kill $J; wait $J 2>/dev/null
sleep 1; confere "ainda jogo após 1 s" "$(head -1 $T/run/estado)" modo=jogo
sleep 1.6
confere modo "$(head -1 $T/run/estado)" modo=eco
confere epp "$(v $C/cpu0/cpufreq/energy_performance_preference)" balance_power
confere gpu_perfil "$(cur)" 2
confere compaction "$(v proc/sys/vm/compaction_proactiveness)" 20
confere sv_up "$(grep -c 'up cronie' $T/sv.log)" 1
confere scx_fim "$(grep -c fim $T/scx.log)" 1

echo "== Steam (reaper SteamLaunch)"
$T/bin/reaper SteamLaunch AppId=570 -- x & S=$!
sleep 0.5
confere modo "$(head -1 $T/run/estado)" modo=jogo
kill $S; sleep 3
confere modo "$(head -1 $T/run/estado)" modo=eco

echo "== launcher do Wine não conta"
bash -c 'exec -a "C:\\windows\\explorer.exe" sleep 5' & E=$!
sleep 0.5; confere modo "$(head -1 $T/run/estado)" modo=eco; kill $E

echo "== forçar pelo comando"
$B jogo; sleep 0.3; confere forcar_jogo "$(head -1 $T/run/estado)" modo=jogo
$B auto; sleep 0.3; confere auto "$(head -1 $T/run/estado)" modo=eco

echo "== crash no modo jogo e restaurar"
$B jogo; sleep 0.3
kill -9 $D; wait $D 2>/dev/null
confere "diário ficou" "$(test -f $T/run/originais && echo sim)" sim
$B restaurar >/dev/null
sleep 0.2
confere epp "$(v $C/cpu3/cpufreq/energy_performance_preference)" balance_performance
confere gpu_nivel "$(v $G/power_dpm_force_performance_level)" auto
confere gpu_perfil "$(cur)" 0
confere gpu_limite "$(v $G/hwmon/hwmon3/power1_cap)" 145000000
confere compaction "$(v proc/sys/vm/compaction_proactiveness)" 20
pkill -f "$T/bin/scx_lavd" 2>/dev/null

echo "== instância única e saída limpa"
$B daemon 2>> $T/daemon.log & D=$!
sleep 0.5
$B daemon 2>/dev/null; confere segunda_instancia "$?" 1
kill $D; wait $D; sleep 0.2
confere epp "$(v $C/cpu3/cpufreq/energy_performance_preference)" balance_performance
confere gpu_perfil "$(cur)" 0
confere diario_apagado "$(test -f $T/run/originais && echo sim || echo nao)" nao
kill $EMU
echo "== resultado: $ok ok, $falha falha(s)"
echo "--- log do daemon"; cat $T/daemon.log
