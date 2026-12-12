insmod /lib/modules/nls_iso8859_1.ko 2>/dev/null
mount -t vfat /dev/vda1 /boot/efi || echo "TESTE erro montando ESP" > /dev/kmsg
mount -t efivarfs efivarfs /sys/firmware/efi/efivars 2>/dev/null
mkdir -p /var/lib/teste
exit 0
