#!/bin/bash
# Teste ponta a ponta do protótipo num sysfs/proc de mentira.
# Parte 1: os 35 testes do nula-gamer original (nada pode ter quebrado).
# Parte 2: estados novos (ausente, ativo), detecção por comportamento, controle de potência, memória.
D0=$(cd "$(dirname "$0")" && pwd)
B=${B:-${CARGO_TARGET_DIR:-$D0/../target}/release/nula-gamer}
T=$(mktemp -d /tmp/ng.XXXX); R=$T/raiz
export NULA_GAMER_RAIZ=$R NULA_GAMER_RUN=$T/run NULA_GAMER_CONFIG=$T/conf NULA_GAMER_SV=$T/bin/sv NULA_GAMER_PROC=$T/fproc NULA_GAMER_DADOS=$T/dados
mkdir -p $T/bin $T/run $T/fproc
python3 -I $D0/fake.py $R criar
mkdir -p $R/sys/kernel/sched_ext
python3 -I $D0/fake.py $R emular & EMU=$!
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
printf '#!/bin/sh\n# fica vivo como o reaper de verdade (o exec direto pro sleep dava corrida no teste)\nsleep 30 & S=$!; trap "kill $S; exit 0" TERM; wait\n' > $T/bin/reaper
chmod +x $T/bin/*
export PATH=$T/bin:$PATH
cat > $T/conf <<E2
espera_saida = 2
pausar_servicos = cronie
gpu_limite_eco = 80
ausente_apos = 600
E2
v() { cat $R/$1 | head -1; }
ok=0; falha=0
confere() { if [ "$2" = "$3" ]; then ok=$((ok+1)); echo "  ok  $1 = $3"; else falha=$((falha+1)); echo "  FALHA $1: esperado '$3', veio '$2'"; fi; }
# o emulador reescreve a tabela (trunca e escreve): se pegar no meio, lê de novo
cur() { for i in 1 2 3 4 5; do x=$(grep '\*' $R/sys/class/drm/card1/device/pp_power_profile_mode | awk '{print $1}'); [ -n "$x" ] && break; sleep 0.03; done; echo "$x"; }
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
confere "lista de jogos (0.3.1)" "$(cat $T/run/jogos)" "$J sleep"

echo "== jogo fecha (espera 2 s)"
kill $J; wait $J 2>/dev/null
sleep 1; confere "ainda jogo após 1 s" "$(head -1 $T/run/estado)" modo=jogo
confere "lista vazia sem jogo" "$(wc -c < $T/run/jogos)" 0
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
confere "lista apagada na saída" "$(test -e $T/run/jogos && echo ficou || echo apagada)" apagada
confere epp "$(v $C/cpu3/cpufreq/energy_performance_preference)" balance_performance
confere gpu_perfil "$(cur)" 0
confere diario_apagado "$(test -f $T/run/originais && echo sim || echo nao)" nao

# ---------------------------------------------------------------- parte 2
cat > $T/conf <<E2
espera_saida = 1
gpu_limite_eco = 80
amostra = 0.5
ausente_apos = 3
jogo_ausente_apos = 0
ativo_calmo = 2
nivel_desce_apos = 2
scx_jogo =
E2
modo() { sed -n 's/^modo=//p' $T/run/estado; }
nivel() { sed -n 's/^nivel=//p' $T/run/estado; }
espera_modo() { for i in $(seq 1 ${2:-800}); do [ "$(modo)" = "$1" ] && return 0; sleep 0.01; done; return 1; }
espera_nivel() { for i in $(seq 1 ${2:-800}); do [ "$(nivel)" = "$1" ] && return 0; sleep 0.01; done; return 1; }
ms() { echo $(( ($(date +%s%N)-$1)/1000000 )); }
gpu() { echo "$1" > $R/$G/gpu_busy_percent; }
psi() { printf 'some avg10=%s avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n' "$1" > $R/proc/pressure/cpu; }
toque() { python3 -I $D0/toque.py $R/dev/input/$1; }

$B daemon 2> $T/daemon2.log & D=$!
sleep 0.5
confere "lê 1 dispositivo de entrada (teclado sim, acelerômetro não)" "$(grep -o 'entradas=[0-9]*' $T/run/estado)" entradas=1

echo "== ausente: ninguém mexe há 3 s"
espera_modo ausente 500; confere modo "$(modo)" ausente
confere epp "$(v $C/cpu2/cpufreq/energy_performance_preference)" power
confere boost "$(v $C/cpufreq/boost)" 0
confere gpu_limite "$(v $G/hwmon/hwmon3/power1_cap)" 87000000
confere gpu_perfil "$(cur)" 2
confere "acelerômetro não é ouvido" "$(toque event1)" sem-leitor
sleep 0.3; confere "acelerômetro não acorda" "$(modo)" ausente

echo "== tocou no teclado: volta na hora"
t0=$(date +%s%N); toque event0 >/dev/null; espera_modo eco; echo "  ausente -> eco em $(ms $t0) ms"
confere modo "$(modo)" eco
confere boost "$(v $C/cpufreq/boost)" 1
confere epp "$(v $C/cpu2/cpufreq/energy_performance_preference)" balance_power
( while :; do python3 -I $D0/toque.py $R/dev/input/event0 >/dev/null; sleep 0.7; done ) & TOQ=$!

echo "== som tocando segura fora do ausente"
echo "state: RUNNING" > $R/proc/asound/card0/pcm0p/sub0/status
kill $TOQ; wait $TOQ 2>/dev/null; sleep 4.5
confere "música, 4 s sem mexer" "$(modo)" eco
echo closed > $R/proc/asound/card0/pcm0p/sub0/status
espera_modo ausente 300; confere "música parou" "$(modo)" ausente
toque event0 >/dev/null; espera_modo eco
( while :; do python3 -I $D0/toque.py $R/dev/input/event0 >/dev/null; sleep 0.7; done ) & TOQ=$!

echo "== ativo: CPU com fila (PSI 25%)"
psi 25.00; espera_modo ativo 300; confere modo "$(modo)" ativo
confere epp "$(v $C/cpu7/cpufreq/energy_performance_preference)" balance_performance
psi 6.00; sleep 3; confere "PSI 6% (entre os limiares) segura" "$(modo)" ativo
psi 0.00; espera_modo eco 500; confere "calmo 2 s" "$(modo)" eco

echo "== compositor usando GPU não é jogo"
sleep 120 & NIRI=$!
echo 50 > $T/taxa-niri
python3 -I $D0/gpu_fake.py $T/fproc $NIRI niri $T/taxa-niri & GF1=$!
gpu 50; sleep 2.5
confere "niri a 50%" "$(modo)" ativo
kill $NIRI $GF1 2>/dev/null; gpu 0; espera_modo eco 600

echo "== jogo nativo sem lista nenhuma: achado pelo comportamento"
cp /bin/sleep $T/bin/jogo-nativo
echo 60 > $T/taxa-jogo
t0=$(date +%s%N)
$T/bin/jogo-nativo 120 & J=$!
python3 -I $D0/gpu_fake.py $T/fproc $J jogo-nativo $T/taxa-jogo & GF2=$!
gpu 70
espera_modo jogo; echo "  detectado em $(ms $t0) ms (pela GPU)"
confere modo "$(modo)" jogo
confere motivo "$(grep -c 'comportamento: jogo-nativo' $T/run/estado)" 1
confere nivel "$(nivel)" 3
confere nice "$(ps -o ni= -p $J | tr -d ' ')" -5

echo "== controle de potência: indie leve (GPU 30%) desce nível"
gpu 30
espera_nivel 2 600; confere nivel "$(nivel)" 2
confere gpu_limite "$(v $G/hwmon/hwmon3/power1_cap)" 123250000
espera_nivel 1 600; confere nivel "$(nivel)" 1
confere gpu_limite "$(v $G/hwmon/hwmon3/power1_cap)" 101500000
confere "perfil leve" "$(cur)" 0
confere "CPU segue cheia" "$(v $C/cpu4/cpufreq/energy_performance_preference)" performance
gpu 60; sleep 3; confere "faixa boa segura o nível" "$(nivel)" 1
echo "== cena pesada (GPU 95%): sobe na hora"
t0=$(date +%s%N); gpu 95; espera_nivel 3; echo "  nível 1 -> 3 em $(ms $t0) ms"
confere gpu_limite "$(v $G/hwmon/hwmon3/power1_cap)" 145000000
confere gpu_perfil "$(cur)" 1
gpu 60; sleep 1
gpu 30; espera_nivel 1 1200; gpu 60; sleep 9
echo "== jogo fecha e o daemon aprende"
kill $J; wait $J 2>/dev/null; kill $GF2 2>/dev/null; gpu 0
espera_modo eco 400; confere modo "$(modo)" eco
confere memoria "$(grep -cP 'jogo-nativo\t1\t1\t' $T/dados/jogos)" 1

echo "== segunda vez: entra no exec, no nível aprendido, sem esperar GPU"
t0=$(date +%s%N); $T/bin/jogo-nativo 30 & J=$!
espera_modo jogo; echo "  troca em $(ms $t0) ms (memória)"
confere modo "$(modo)" jogo
confere nivel "$(nivel)" 1
kill $J; wait $J 2>/dev/null

kill $TOQ 2>/dev/null; kill $D; wait $D
confere "saída limpa" "$(v $C/cpu3/cpufreq/energy_performance_preference)" balance_performance
kill $EMU
echo "--- log parte 2"; cat $T/daemon2.log
echo "== resultado: $ok ok, $falha falha(s)"
echo "--- log do daemon"; cat $T/daemon.log
