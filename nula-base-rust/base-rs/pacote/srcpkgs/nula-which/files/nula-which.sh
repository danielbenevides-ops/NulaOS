# /etc/profile.d/nula-which.sh — NulaOS: which em Rust, OPT-IN.
# Por padrão não faz nada. Pra usar:  export NULA_WHICH=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/which/bin/which
if [ "${NULA_WHICH:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/which/bin:*) ;;
		*) PATH="/usr/lib/nula/which/bin:$PATH" ;;
	esac
fi
