# /etc/profile.d/nula-kmod.sh — NulaOS: lsmod, modinfo, depmod e modprobe em Rust, OPT-IN.
# Por padrão não faz nada. Pra usar:  export NULA_KMOD=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/kmod/bin/lsmod (modinfo, depmod, modprobe)
# Só muda o PATH do shell: o kernel continua chamando /usr/bin/modprobe (o do kmod em C) e os
# scripts de boot e do xbps (que rodam depmod) também não passam por aqui.
# O modprobe em Rust só faz as consultas (-c, -D, -n, -R, --show-modversions...); carregar ou
# remover módulo de verdade é repassado ao /usr/bin/kmod com os mesmos argumentos.
if [ "${NULA_KMOD:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/kmod/bin:*) ;;
		*) PATH="/usr/lib/nula/kmod/bin:$PATH" ;;
	esac
fi
