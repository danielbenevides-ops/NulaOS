# /etc/profile.d/nula-procps.sh — NulaOS: pgrep, free, uptime e vmstat em Rust, OPT-IN.
# Por padrão não faz nada. Pra usar:  export NULA_PROCPS=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/procps/bin/pgrep (free, uptime, vmstat)
# pkill e pidwait continuam sendo os do procps-ng.
if [ "${NULA_PROCPS:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/procps/bin:*) ;;
		*) PATH="/usr/lib/nula/procps/bin:$PATH" ;;
	esac
fi
