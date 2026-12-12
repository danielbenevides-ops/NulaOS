#!/bin/bash
# Prepara o rootfs de teste com o MESMO trabalho pra todos os inits:
#   montar proc/sys/dev/run/devpts/shm/cgroup2/tmp, raiz rw, hostname, lo up, 1 sysctl,
#   [cenário B: udevd + coldplug], 20 serviços longos, agetty no ttyS0, medidor.
# uso: montar_rootfs.sh <rootfs> <A|B> <nulit> <medidor>
set -e
R=$1; CEN=$2; NULIT=$3; MED=$4; N=20
install -m755 "$NULIT" $R/usr/local/sbin/nulit
install -m755 "$MED" $R/usr/local/bin/medidor
install -m755 "$(dirname $0)/t0/t0" $R/usr/local/bin/t0
for i in $(seq 1 $N); do cp $R/usr/bin/sleep $R/usr/local/bin/servico$i; done
echo nula-teste > $R/etc/hostname
echo 'vm.swappiness = 10' > $R/etc/teste-sysctl.conf
mkdir -p $R/etc/teste
UDEV=0; [ "$CEN" = B ] && UDEV=1

# ---- estágio 1 em shell (runit e s6 usam, como no Void / s6-linux-init) ----
cat > $R/etc/teste/estagio1.sh <<E1
#!/bin/sh
PATH=/usr/bin:/usr/sbin:/bin:/sbin
mountpoint -q /proc || mount -o nosuid,noexec,nodev -t proc proc /proc
mountpoint -q /sys || mount -o nosuid,noexec,nodev -t sysfs sys /sys
mountpoint -q /run || mount -o mode=0755,nosuid,nodev -t tmpfs run /run
mountpoint -q /dev || mount -o mode=0755,nosuid -t devtmpfs dev /dev
mkdir -p -m0755 /dev/pts /dev/shm
mountpoint -q /dev/pts || mount -o mode=0620,gid=5,nosuid,noexec -n -t devpts devpts /dev/pts
mountpoint -q /dev/shm || mount -o mode=1777,nosuid,nodev -n -t tmpfs shm /dev/shm
mountpoint -q /sys/fs/cgroup || mount -t cgroup2 -o nsdelegate cgroup2 /sys/fs/cgroup
if [ $UDEV = 1 ]; then
  /usr/lib/systemd/systemd-udevd --daemon
  udevadm trigger --action=add --type=subsystems
  udevadm trigger --action=add --type=devices
  udevadm settle
fi
mount -o remount,rw /
mount -t tmpfs -o mode=1777,nosuid,nodev tmpfs /tmp
hostname -F /etc/hostname
ip link set lo up
sysctl -q -p /etc/teste-sysctl.conf
E1
chmod 755 $R/etc/teste/estagio1.sh

# ---- runit (C, 2.1.2 do Ubuntu) ----
printf '#!/bin/sh\nexec /etc/teste/estagio1.sh\n' > $R/etc/runit/1
printf '#!/bin/sh\nPATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/usr/bin:/bin\nexec env - PATH=$PATH runsvdir -P /etc/service\n' > $R/etc/runit/2
printf '#!/bin/sh\nexit 0\n' > $R/etc/runit/3
chmod 755 $R/etc/runit/1 $R/etc/runit/2 $R/etc/runit/3
rm -rf $R/etc/sv-teste $R/etc/service/*; mkdir -p $R/etc/sv-teste
mk_sv() { mkdir -p $R/etc/sv-teste/$1; printf '#!/bin/sh\nexec %s\n' "$2" > $R/etc/sv-teste/$1/run; chmod 755 $R/etc/sv-teste/$1/run; ln -sfn /etc/sv-teste/$1 $R/etc/service/$1; }
for i in $(seq 1 $N); do mk_sv servico$i "/usr/local/bin/servico$i infinity"; done
mk_sv getty "/usr/sbin/agetty -L 115200 ttyS0 vt100"
mk_sv medidor "/usr/local/bin/medidor $N"

# ---- s6 (s6-svscan como PID 1 depois do estágio 1 em shell) ----
rm -rf $R/etc/s6; mkdir -p $R/etc/s6/sv
for s in $(ls $R/etc/sv-teste); do mkdir -p $R/etc/s6/sv/$s; cp $R/etc/sv-teste/$s/run $R/etc/s6/sv/$s/run; done
printf '#!/bin/sh\n/etc/teste/estagio1.sh\nexec /usr/bin/s6-svscan /etc/s6/sv\n' > $R/etc/s6/init; chmod 755 $R/etc/s6/init

# ---- finit 4.7 (ele mesmo monta pelo fstab e cuida do hostname) ----
cat > $R/etc/fstab <<F
/dev/vda  /         ext4     defaults                 0 0
proc      /proc     proc     nosuid,noexec,nodev      0 0
sysfs     /sys      sysfs    nosuid,noexec,nodev      0 0
devtmpfs  /dev      devtmpfs mode=0755,nosuid         0 0
tmpfs     /run      tmpfs    mode=0755,nosuid,nodev   0 0
tmpfs     /tmp      tmpfs    mode=1777,nosuid,nodev   0 0
F
[ -L $R/lib ] || { mkdir -p $R/lib/systemd; ln -sfn /usr/lib/systemd/systemd-udevd $R/lib/systemd/systemd-udevd; }
mkdir -p $R/etc/finit.d/off $R/lib/finit/system-off
mv $R/etc/finit.d/*.conf $R/etc/finit.d/off/ 2>/dev/null || true
mv $R/lib/finit/system/90-testserv.conf $R/lib/finit/system-off/ 2>/dev/null || true
if [ $UDEV = 0 ]; then mv $R/lib/finit/system/10-hotplug.conf $R/lib/finit/system-off/ 2>/dev/null || true
else [ -e $R/lib/finit/system/10-hotplug.conf ] || mv $R/lib/finit/system-off/10-hotplug.conf $R/lib/finit/system/; fi
{
  echo 'runlevel 2'
  echo 'task [S] /usr/sbin/sysctl -q -p /etc/teste-sysctl.conf -- sysctl'
  for i in $(seq 1 $N); do echo "service [2345] /usr/local/bin/servico$i infinity -- servico$i"; done
  echo 'tty [12345] /usr/sbin/agetty -L 115200 ttyS0 vt100 noclear nowait'
  echo "service [2345] log:console /usr/local/bin/medidor $N -- medidor"
} > $R/etc/finit.conf

# ---- systemd 255 ----
U=$R/etc/systemd/system
rm -f $U/servico*.service $U/medidor.service $U/multi-user.target.wants/servico* $U/multi-user.target.wants/medidor*
mkdir -p $U/multi-user.target.wants
for i in $(seq 1 $N); do
  printf '[Service]\nExecStart=/usr/local/bin/servico%s infinity\n[Install]\nWantedBy=multi-user.target\n' $i > $U/servico$i.service
  ln -sf ../servico$i.service $U/multi-user.target.wants/servico$i.service
done
printf '[Service]\nExecStart=/usr/local/bin/medidor %s\nStandardOutput=journal+console\n[Install]\nWantedBy=multi-user.target\n' $N > $U/medidor.service
ln -sf ../medidor.service $U/multi-user.target.wants/medidor.service
cp $R/etc/teste-sysctl.conf $R/etc/sysctl.d/99-teste.conf
for u in systemd-udevd.service systemd-udevd-control.socket systemd-udevd-kernel.socket systemd-udev-trigger.service systemd-udev-settle.service; do
  if [ $UDEV = 0 ]; then ln -sfn /dev/null $U/$u; else rm -f $U/$u; fi
done
# mesmo getty dos outros (agetty no ttyS0), sem os 6 getty de tty1-6 que o Ubuntu sobe sem logind.
# (no cenário A não há udev, então o serial-getty@ttyS0 padrão nem sobe: espera dev-ttyS0.device)
rm -f $U/getty-teste.service $U/multi-user.target.wants/getty-teste.service
for u in serial-getty@ttyS0.service getty-static.service getty@tty1.service; do ln -sfn /dev/null $U/$u; done
printf '[Service]\nExecStart=/usr/sbin/agetty -L 115200 ttyS0 vt100\nRestart=always\n[Install]\nWantedBy=multi-user.target\n' > $U/getty-teste.service
ln -sf ../getty-teste.service $U/multi-user.target.wants/getty-teste.service

# ---- Nulit ----
rm -rf $R/etc/nulit; mkdir -p $R/etc/nulit/servicos
printf 'raiz = rw\ntmp = tmpfs\ncgroup2 = sim\n' > $R/etc/nulit/nulit.conf
for i in $(seq 1 $N); do printf 'exec = servico%s infinity\n' $i > $R/etc/nulit/servicos/servico$i; done
printf 'exec = agetty -L 115200 ttyS0 vt100\nprioridade = 100\n' > $R/etc/nulit/servicos/getty
printf 'exec = medidor %s\nprioridade = -10\n' $N > $R/etc/nulit/servicos/medidor
printf 'exec = sysctl -q -p /etc/teste-sysctl.conf\ntipo = unico\n' > $R/etc/nulit/servicos/sysctl
if [ $UDEV = 1 ]; then
  printf 'exec = /usr/lib/systemd/systemd-udevd\npronto = notify\n' > $R/etc/nulit/servicos/udevd
  printf 'exec = udevadm trigger --action=add --type=subsystems\ntipo = unico\ndepende = udevd\n' > $R/etc/nulit/servicos/udev-sub
  printf 'exec = udevadm trigger --action=add --type=devices\ntipo = unico\ndepende = udev-sub\n' > $R/etc/nulit/servicos/udev-dev
fi
chroot $R /usr/local/sbin/nulit compilar
