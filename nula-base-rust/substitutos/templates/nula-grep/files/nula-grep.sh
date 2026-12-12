# /etc/profile.d/nula-grep.sh — NulaOS: grep do uutils (Rust), OPT-IN.
# Por padrao NAO faz nada: o grep continua sendo o GNU (/usr/bin/grep).
# Pra usar a versao Rust:  export NULA_GREP=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/grep/bin/grep ...
# Saida igual ao GNU em 59 de 60 casos testados, mas -i/-v/-w/-o ficaram 3-6x
# mais lentos em arquivo grande (busca fixa e -r ficaram 3-4x MAIS rapidas). Ver README.
if [ "${NULA_GREP:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/grep/bin:*) ;;
		*) PATH="/usr/lib/nula/grep/bin:$PATH" ;;
	esac
	export PATH
fi
