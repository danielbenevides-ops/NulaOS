# /etc/profile.d/nula-lspci.sh — NulaOS: lspci em Rust, OPT-IN.
# Por padrão não faz nada. Pra usar:  export NULA_LSPCI=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/pciutils/bin/lspci
if [ "${NULA_LSPCI:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/pciutils/bin:*) ;;
		*) PATH="/usr/lib/nula/pciutils/bin:$PATH" ;;
	esac
fi
