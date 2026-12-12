# NulaOS: no reboot, carrega o kernel pra pular a placa-mãe.
# Quem faz o pulo é o 90-kexec.sh do próprio Void (kexec -e), depois de desmontar tudo.
# Se o kexec estiver desligado (à mão ou sozinho, por falha), não carrega nada e o reboot passa pela placa.
if [ -z "$IS_CONTAINER" ] && [ -n "$(find /run/runit/reboot -perm -u+x 2>/dev/null)" ] &&
    command -v nulit >/dev/null
then
    msg "NulaOS: preparando reinício sem passar pela placa..."
    nulit kexec preparar || msg "NulaOS: vai pela placa mesmo"
fi
