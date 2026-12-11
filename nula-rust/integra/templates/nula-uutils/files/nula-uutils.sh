# /etc/profile.d/nula-uutils.sh — NulaOS: coloca os utilitarios do uutils (Rust) na frente do PATH.
# cp, mv e rm NAO estao aqui de proposito: continuam vindo do GNU coreutils (/usr/bin)
# por causa dos problemas de TOCTOU em aberto que a auditoria achou (Ubuntu fez o mesmo em abril/2026).
# Pra desligar sem desinstalar: export NULA_UUTILS=0 antes de carregar o profile.
if [ "${NULA_UUTILS:-1}" != 0 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/uutils/bin:*) ;;
		*) PATH="/usr/lib/nula/uutils/bin:$PATH" ;;
	esac
	export PATH
fi
