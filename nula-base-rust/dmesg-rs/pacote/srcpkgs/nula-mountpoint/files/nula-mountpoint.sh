# /etc/profile.d/nula-mountpoint.sh — NulaOS: mountpoint em Rust, OPT-IN.
# Por padrão não faz nada. Pra usar:  export NULA_MOUNTPOINT=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/util-linux/bin/mountpoint
# Os scripts de boot do runit não leem o profile: lá continua o mountpoint do util-linux.
if [ "${NULA_MOUNTPOINT:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/util-linux/bin:*) ;;
		*) PATH="/usr/lib/nula/util-linux/bin:$PATH" ;;
	esac
fi
