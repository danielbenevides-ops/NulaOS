# NulaOS: se este boot veio de um kexec, confere em segundo plano se a placa de vídeo voltou.
# Se não voltar no prazo, desliga o kexec e reinicia pela placa (ver /etc/nulit/reinicio.conf).
if [ -z "$IS_CONTAINER" ] && command -v nulit >/dev/null; then
    nulit kexec conferir >/dev/null 2>&1 &
fi
