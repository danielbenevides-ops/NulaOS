# /etc/profile.d/nula-findutils.sh — NulaOS: find/xargs do uutils (Rust), OPT-IN.
# Por padrao NAO faz nada: o find/xargs continua sendo o GNU (/usr/bin).
# Pra usar a versao Rust:  export NULA_FINDUTILS=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/findutils/bin/find ...
# Por que opt-in: -cnewer da resultado errado, -regextype so aceita 4 tipos,
# xargs -t imprime o ambiente inteiro, e o find e 10-50% mais lento (ver README).
if [ "${NULA_FINDUTILS:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/findutils/bin:*) ;;
		*) PATH="/usr/lib/nula/findutils/bin:$PATH" ;;
	esac
	export PATH
fi
