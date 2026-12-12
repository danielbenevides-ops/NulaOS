. /boot/efi/plano
if [ "$GPU" = sim ]; then
	for m in ttm drm_ttm_helper drm_vram_helper bochs; do insmod /lib/modules/$m.ko; done
fi
exit 0
