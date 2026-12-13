# /etc/profile.d/nula-procps.sh — NulaOS: pgrep, pkill, pidwait, pidof, pmap, ps, vmstat, w, free, uptime e pwdx em Rust, OPT-IN.
# Por padrão não faz nada. Pra usar:  export NULA_PROCPS=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/procps/bin/pgrep (pkill, pidwait, pidof, pmap, ps, vmstat, w, free, uptime, pwdx)
# O sysctl continua sendo o do procps-ng. O ps em Rust responde quando a saída não é
# um terminal (scripts, ps aux | grep); no terminal e nas opções raras ele chama o /usr/bin/ps do C.
if [ "${NULA_PROCPS:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/procps/bin:*) ;;
		*) PATH="/usr/lib/nula/procps/bin:$PATH" ;;
	esac
fi
