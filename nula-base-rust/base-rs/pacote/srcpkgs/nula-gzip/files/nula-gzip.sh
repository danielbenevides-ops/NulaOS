# /etc/profile.d/nula-gzip.sh — NulaOS: gzip em Rust, OPT-IN.
# Por padrão não faz nada. Pra usar:  export NULA_GZIP=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/gzip/bin/gzip
if [ "${NULA_GZIP:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/gzip/bin:*) ;;
		*) PATH="/usr/lib/nula/gzip/bin:$PATH" ;;
	esac
fi
