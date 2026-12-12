. /boot/efi/plano
k() { echo "TESTE $*" > /dev/kmsg; }
n=$(cat /var/lib/teste/n 2>/dev/null || echo 0); n=$((n+1)); echo $n > /var/lib/teste/n; sync
bc=$(efibootmgr 2>/dev/null | sed -n 's/BootCurrent: //p')
k "boot $n veio_de_kexec=$(grep -c nula.kexec=1 /proc/cmdline) BootCurrent=$bc"
printf 'modo = %s\nconferir_gpu = %s\nprazo_gpu_s = 20\ncarregar_cedo = %s\n' "${RMODO:-kexec}" "${CONFERIR:-sim}" "${CEDO:-nao}" > /etc/nulit/reinicio.conf
case $MODO in
reinicio)
	# em segundo plano: o Nulit chega no "tudo pronto" (e mede/carrega cedo) antes do reboot
	if [ $n -le $N ]; then ( sleep ${ESPERA:-3}; k "reiniciando"; reboot ) & else ( k FIM; sleep 1; poweroff ) & fi ;;
efi)
	if [ $n = 1 ]; then
		nula-boot-direto gerar 2>&1 | while read -r l; do k "$l"; done
		nula-boot-direto cadastrar 2>&1 | while read -r l; do k "$l"; done
		nula-boot-direto cadastrar 2>&1 | while read -r l; do k "de novo: $l"; done
		efibootmgr | while read -r l; do k "efi: $l"; done
		sleep 1; nula-reiniciar --placa
	else
		efibootmgr | while read -r l; do k "efi: $l"; done
		k FIM; sleep 1; poweroff
	fi ;;
gpufalha)
	case $n in
	1) sleep 2; k "reiniciando"; reboot ;;
	2) k "esperando a conferencia da GPU" ;;
	*) nulit kexec status | while read -r l; do k "status: $l"; done; k FIM; sleep 1; poweroff ;;
	esac ;;
suspender)
	k "pronto pra suspender" ;;
bios)
	if [ $n = 1 ]; then ( sleep 2; k "pedindo a BIOS"; nula-reiniciar --bios 2>&1 | while read -r l; do k "$l"; done ) & fi ;;
esac
exit 0
