k() { echo "TESTE $*" > /dev/kmsg; }
k "botao $*"
/usr/libexec/nula-botao "$@"
case $? in 3) k "ignorado (logo depois de acordar)" ;; *) k "acordou" ;; esac
