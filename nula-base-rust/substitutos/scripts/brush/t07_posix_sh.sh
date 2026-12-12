# coisas que scripts de /etc e do runit fazem
PATH=/usr/bin:/bin; export PATH
umask 022; umask
[ -r /etc/passwd ] && echo legivel
for f in /etc/host*; do [ -e "$f" ] && echo "${f##*/}"; done | sort
command -v ls >/dev/null && echo tem-ls; type cd | head -1
x=; [ -z "$x" ] && [ -n "a" ] && echo testes; test 3 -gt 2 && echo num
eval 'y=avaliado'; echo $y; set -- $(echo "a b c"); echo $2
. /dev/null; echo source-ok; printf '%s|%d|%x\n' str 42 255
echo "$(( 0x10 + 010 ))"; s='a*'; echo "$s"; echo $(echo '*.nao')
