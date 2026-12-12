v="/usr/lib/libfoo.so.1.2"; echo "${v##*/} ${v%.*} ${v%%.*} ${v#*/} ${#v} ${v/lib/LIB} ${v//l/L} ${v:5:3} ${u:-padrao} ${u:=x}$u ${v^^} ${v:(-3)}"
set -- a "b c" d; echo "$#" "$@" "$*"; for i in "$@"; do echo "[$i]"; done
IFS=: read -r a b c <<< "1:2:3"; echo "$a-$b-$c"
x=$(printf '%s\n' um dois | tail -1); echo "$x" $((2**10 % 7)) $(( (3+4)*2 ))
echo $'tab\there' "$(echo "aninhado $(echo fundo)")"
