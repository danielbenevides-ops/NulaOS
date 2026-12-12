# /etc/profile.d/nula-dmesg.sh — NulaOS: dmesg em Rust, OPT-IN.
# Por padrão não faz nada. Pra usar:  export NULA_DMESG=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/util-linux/bin/dmesg
if [ "${NULA_DMESG:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/util-linux/bin:*) ;;
		*) PATH="/usr/lib/nula/util-linux/bin:$PATH" ;;
	esac
fi
