# /etc/profile.d/nula-iputils.sh — NulaOS: tracepath, arping e clockdiff em Rust, OPT-IN.
# Por padrão não faz nada. Pra usar:  export NULA_IPUTILS=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/iputils/bin/tracepath (e as outras da mesma pasta).
# Sem capacidades no arquivo, igual ao iputils do Void (lá só o ping ganha cap_net_raw):
# arping e clockdiff precisam de root, tracepath não.
if [ "${NULA_IPUTILS:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/iputils/bin:*) ;;
		*) PATH="/usr/lib/nula/iputils/bin:$PATH" ;;
	esac
fi
