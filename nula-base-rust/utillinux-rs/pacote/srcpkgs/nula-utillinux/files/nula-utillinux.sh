# /etc/profile.d/nula-utillinux.sh — NulaOS: ferramentas do util-linux em Rust, OPT-IN.
# Por padrão não faz nada. Pra usar:  export NULA_UTILLINUX=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/utillinux/bin/getopt (e as outras da mesma pasta).
# O que o Rust não faz (opção rara, tradução, terminal em alguns casos) ele passa pro
# programa em C do util-linux, em /usr/bin, com os mesmos argumentos.
if [ "${NULA_UTILLINUX:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/utillinux/bin:*) ;;
		*) PATH="/usr/lib/nula/utillinux/bin:$PATH" ;;
	esac
fi
