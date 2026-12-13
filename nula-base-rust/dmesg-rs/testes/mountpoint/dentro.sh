#!/bin/bash
# roda DENTRO de unshare -m: monta o cenário em $1 e compara os dois mountpoint ($2=C, $3=Rust)
T=$1; C=$2; R=$3; ok=0; bad=0
mount --make-rprivate / 2>/dev/null
mkdir -p $T && mount -t tmpfs base $T && cd $T || exit 9
mkdir -p a b "sp ace" "$(printf 'ta\tb')" "$(printf 'nova\nlinha')" 'bar\ra' ação over/x deep/1/2/3 same plain
touch arq arqmnt
mount -t tmpfs ta a; mount --bind plain b; mount -t tmpfs tsp "sp ace"; mount -t tmpfs tt "$(printf 'ta\tb')"
mount -t tmpfs tn "$(printf 'nova\nlinha')"; mount -t tmpfs tbs 'bar\ra'; mount -t tmpfs tu ação
mount --bind arq arqmnt; mount -t tmpfs tx over/x; mount -t tmpfs tover over; mkdir -p over/x
mount -t tmpfs td deep/1/2; mount --bind same same
ln -s a lnk_a; ln -s plain lnk_plain; ln -s nada lnk_quebrado; ln -s /dev/vda lnk_dev
L=$T/longo; for i in $(seq 1 45); do L="$L/diretorio_com_nome_comprido_$i"; done; mkdir -p "$L"; mount -t tmpfs tl "$L"
CASOS=(/ /home /proc /dev /dev/shm /sys /nope "" $T $T/ $T// "$T/a" a ./a a/ a// "a/." "./a/../a" a/.. . .. b "b/" "sp ace" "$(printf 'ta\tb')" "$(printf 'nova\nlinha')" 'bar\ra' ação
  arq arqmnt over over/x deep deep/1 deep/1/2 deep/1/2/3 same plain lnk_a lnk_plain lnk_quebrado lnk_dev "$L" "$L/" /dev/vda /dev/null /dev/zram0 /dev/vdb $T//a "$T/./a" "//$T/a" /tmp/../tmp "x$(printf '\377')y")
OPTS=("" "-q" "-d" "-x" "--nofollow" "-q -d" "-d -x" "-x --nofollow" "--nofollow -d" "-qx" "--fs" "--no" "--dev" "--q")
for c in "${CASOS[@]}"; do
  for o in "${OPTS[@]}"; do
    a=$($C $o -- "$c" 2>&1; echo "rc=$?"); b=$($R $o -- "$c" 2>&1 | sed "s|^$R:|$C:|"; echo "rc=${PIPESTATUS[0]}")
    if [ "$a" == "$b" ]; then ok=$((ok+1)); else bad=$((bad+1)); echo "DIFERE caso='$c' opts='$o'"; diff <(echo "$a") <(echo "$b") | head -5; fi
  done
done
# sem argumento, argumentos demais, opções ruins, ajuda e versão (a versão difere de propósito)
for o in "" "a b" "-z /" "--bogus /" "-h" "--help /" "-q" "-- -q" "-hq" "-zq /" "--nofollow -x /dev/vda" "-x --nofollow /x"; do
  a=$($C $o 2>&1; echo "rc=$?"); b=$($R $o 2>&1 | sed "s|^$R:|$C:|"; echo "rc=${PIPESTATUS[0]}")
  if [ "$a" == "$b" ]; then ok=$((ok+1)); else bad=$((bad+1)); echo "DIFERE opts='$o'"; diff <(echo "$a") <(echo "$b") | head -5; fi
done
for o in "/" "/home" "-h" "-d /" "-x /dev/vda"; do
  a=$($C $o 2>&1 >/dev/full; echo "rc=$?"); b=$($R $o 2>&1 >/dev/full; echo "rc=$?")
  if [ "$a" == "$b" ]; then ok=$((ok+1)); else bad=$((bad+1)); echo "DIFERE full opts='$o'"; diff <(echo "$a") <(echo "$b") | head -5; fi
done
echo "iguais=$ok diferentes=$bad"
