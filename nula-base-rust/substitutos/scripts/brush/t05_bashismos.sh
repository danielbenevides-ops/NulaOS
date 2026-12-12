arr=(a b "c d"); arr+=(e); echo "${#arr[@]} ${arr[2]} ${arr[@]:1:2} ${!arr[@]}"
declare -A m=([k]=v [x]=y); echo "${m[k]} ${#m[@]}"; for k in $(printf '%s\n' "${!m[@]}" | sort); do echo "$k=${m[$k]}"; done
[[ "abc123" =~ ^([a-z]+)([0-9]+)$ ]] && echo "${BASH_REMATCH[1]} ${BASH_REMATCH[2]}"
[[ foo == f* ]] && echo glob-ok; s="x y"; [[ $s == "x y" ]] && echo quote-ok
printf '%q\n' "a b'c"; printf -v out '%05d' 42; echo "$out"
mapfile -t L < <(printf '1\n2\n3\n'); echo "${L[*]}"; echo {1..5} {a..c} x{1,2}y
let n=5*3; ((n++)); echo $n; echo "${FUNCNAME[0]:-main}"; shopt -s nullglob; echo /naoexiste/* fim
read -r -a parts <<< "p1 p2 p3"; echo "${parts[1]}"; echo "${BASH_VERSINFO[0]:-?}" >/dev/null
